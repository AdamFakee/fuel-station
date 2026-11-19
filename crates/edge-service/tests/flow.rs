//! Test tích hợp: chạy cả controller + FSM + bộ giả lập, thời gian được "tua nhanh".

use std::sync::{Arc, Mutex};
use std::time::Duration;

use edge_service::{Authorization, Controller, Output, PumpLink, SimTransport};
use montech_codec::DeviceState;
use montech_sim::SimPump;
use pump_fsm::{Config, Machine, Outcome};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

const SERIAL: u32 = 1234;

struct Rig {
    pump: Arc<Mutex<SimPump>>,
    auth_tx: mpsc::Sender<Authorization>,
    out_rx: mpsc::Receiver<Output>,
    _controller: JoinHandle<()>,
}

fn start(ready_timeout_ms: u32) -> Rig {
    let pump = Arc::new(Mutex::new(SimPump::new(SERIAL)));

    let physics = Arc::clone(&pump);
    tokio::spawn(async move {
        loop {
            sleep(Duration::from_millis(100)).await;
            physics.lock().unwrap().tick(100);
        }
    });

    let link = PumpLink::new(SimTransport::new(Arc::clone(&pump)), SERIAL);
    let machine = Machine::new(Config { ready_timeout_ms });
    let controller = Controller::new(link, machine, Duration::from_millis(200));

    let (auth_tx, auth_rx) = mpsc::channel(8);
    let (out_tx, out_rx) = mpsc::channel(32);
    let handle = tokio::spawn(controller.run(auth_rx, out_tx));
    Rig {
        pump,
        auth_tx,
        out_rx,
        _controller: handle,
    }
}

async fn next_output(rig: &mut Rig) -> Output {
    timeout(Duration::from_secs(60), rig.out_rx.recv())
        .await
        .expect("quá thời gian chờ")
        .expect("kênh đã đóng")
}

#[tokio::test(start_paused = true)]
async fn full_fueling_stops_at_limit_and_locks() {
    let mut rig = start(60_000);
    rig.auth_tx
        .send(Authorization { limit_ml: 3_000 })
        .await
        .unwrap();

    sleep(Duration::from_secs(1)).await;
    rig.pump.lock().unwrap().set_trigger(true);

    assert_eq!(
        next_output(&mut rig).await,
        Output::Record(Outcome::Completed {
            dispensed_ml: 3_000,
            seq: 1
        })
    );

    sleep(Duration::from_secs(1)).await;
    let pump = rig.pump.lock().unwrap();
    assert!(!pump.is_allowed(), "cột bơm phải khoá lại sau khi xong");
    assert_eq!(pump.state(), DeviceState::Idle);
}

#[tokio::test(start_paused = true)]
async fn unused_authorization_times_out_and_locks() {
    let mut rig = start(1_000);
    rig.auth_tx
        .send(Authorization { limit_ml: 5_000 })
        .await
        .unwrap();

    assert_eq!(
        next_output(&mut rig).await,
        Output::Record(Outcome::TimedOut)
    );

    sleep(Duration::from_secs(1)).await;
    assert!(!rig.pump.lock().unwrap().is_allowed());
}

#[tokio::test(start_paused = true)]
async fn pumping_outside_the_system_raises_alert_and_relocks() {
    let mut rig = start(60_000);
    sleep(Duration::from_millis(500)).await;

    // Bộ số khởi động lại -> về chế độ thủ công, rồi có người bóp cò.
    {
        let mut pump = rig.pump.lock().unwrap();
        pump.power_cycle();
        pump.set_trigger(true);
    }

    assert!(matches!(next_output(&mut rig).await, Output::Alert(_)));

    sleep(Duration::from_secs(1)).await;
    assert!(
        rig.pump.lock().unwrap().is_remote(),
        "controller phải giành lại quyền điều khiển"
    );
}
