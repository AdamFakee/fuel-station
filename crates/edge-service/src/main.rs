//! Demo chạy trọn một lượt đổ trên bộ giả lập: cargo run -p edge-service

use std::sync::{Arc, Mutex};
use std::time::Duration;

use edge_service::{Authorization, Controller, Output, PumpLink, SimTransport};
use montech_sim::SimPump;
use pump_fsm::{Config, Machine};
use tokio::sync::mpsc;
use tokio::time::sleep;

const PUMP_SERIAL: u32 = 1234;

#[tokio::main]
async fn main() {
    let pump = Arc::new(Mutex::new(SimPump::new(PUMP_SERIAL)));

    // "Thế giới vật lý": nhiên liệu chảy theo thời gian.
    let physics = Arc::clone(&pump);
    tokio::spawn(async move {
        loop {
            sleep(Duration::from_millis(100)).await;
            physics.lock().unwrap().tick(100);
        }
    });

    // "Tài xế": bóp cò sau 1,5 giây, nhả sau 6 giây.
    let driver = Arc::clone(&pump);
    tokio::spawn(async move {
        sleep(Duration::from_millis(1_500)).await;
        println!("[tài xế] bóp cò");
        driver.lock().unwrap().set_trigger(true);
        sleep(Duration::from_secs(6)).await;
        driver.lock().unwrap().set_trigger(false);
    });

    let link = PumpLink::new(SimTransport::new(Arc::clone(&pump)), PUMP_SERIAL);
    let machine = Machine::new(Config::default());
    let controller = Controller::new(link, machine, Duration::from_millis(200));

    let (auth_tx, auth_rx) = mpsc::channel(8);
    let (out_tx, mut out_rx) = mpsc::channel(32);
    let task = tokio::spawn(controller.run(auth_rx, out_tx));

    println!("[mini server] xe + tài xế hợp lệ, cho đổ tối đa 3 lít");
    auth_tx
        .send(Authorization { limit_ml: 3_000 })
        .await
        .unwrap();

    while let Some(output) = out_rx.recv().await {
        println!("[controller] {output:?}");
        if matches!(output, Output::Record(_)) {
            break;
        }
    }

    // Cho controller kịp khoá cột bơm rồi mới dừng.
    sleep(Duration::from_millis(500)).await;
    let locked = !pump.lock().unwrap().is_allowed();
    println!("[kiểm tra] cột bơm đã khoá lại: {locked}");

    drop(auth_tx);
    task.await.unwrap();
}
