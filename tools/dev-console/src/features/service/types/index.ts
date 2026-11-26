/** Trạng thái dịch vụ do lệnh Tauri `service_status` trả về (xem `src-tauri/src/service.rs`). */
export interface ServiceStatus {
  running: boolean;
  pid: number | null;
  /** `dev-console` (ta bật) hoặc `bên ngoài` (tiến trình khác, nhận ra qua edge.pid). */
  started_by: string | null;
  uptime_s: number | null;
  exe: string | null;
  server_url: string | null;
  /** `http` = server thật, `mock` = dữ liệu giả. */
  cloud: string;
  catalog_file: string | null;
}

/** Một trụ trong DB của dịch vụ cộng với tình trạng chạy suy từ nhật ký (`service_pumps`). */
export interface ServicePump {
  id: number;
  name: string;
  enabled: number;
  com_port: string | null;
  sensor_serial: number | null;
  baud: number | null;
  terminal_id: string | null;
  terminal_host: string | null;
  terminal_port: number | null;
  last_state: string | null;
  last_state_at: number | null;
  sales_today: number;
  ml_today: number;
  /** `chạy`, `lỗi`, `dừng` hoặc `chưa rõ`. */
  runtime_state: string;
  runtime_note: string;
}

/** Kết quả `cloud_check`. */
export interface CloudCheck {
  server: string;
  reachable: boolean;
  health_ms: number;
  health_error: string | null;
  authenticated: boolean;
  auth_error: string | null;
  local_cursor: string;
  server_cursor: number | null;
  pending_changes: number | null;
  /** true khi còn nhiều hơn số đếm được (số trên chỉ là mốc chặn). */
  pending_capped?: boolean;
  /** Mã trạm mà khóa API này thuộc về (server trả khi khóa hợp lệ). */
  station_code?: string | null;
  /** Kết luận cụ thể kèm cách xử lý (xem `diagnosis.rs`). */
  diagnosis: { code: string; level: 'ok' | 'warning' | 'error'; title: string; hint: string };
  /** 7 ký tự cuối của khóa trong edge.conf, để đối chiếu với trang admin. */
  key_tail: string | null;
  /** Vài dòng lỗi gần nhất của dịch vụ khi nói chuyện với server. */
  service_errors: string[];
}

export interface ServerCredential {
  method: string;
  external_id: string;
  status: string;
  has_face: boolean;
}

/** Kết quả `server_config`: cấu hình đầy đủ của trạm đang có trên server. */
export interface ServerConfig {
  server: string;
  cursor: number;
  pumps: {
    pump: { edge_pump_id: number; name: string; code?: string; enabled: boolean; _version: number };
    sensor: { com_port: string; serial: number; baud: number; _version: number } | null;
    terminal: {
      host: string;
      port: number;
      https: boolean;
      terminal_code: string;
      username: string;
      password?: string;
      _version: number;
    } | null;
  }[];
  drivers: {
    code: string;
    full_name: string;
    status: string;
    valid_from: string | null;
    valid_to: string | null;
    credentials: ServerCredential[];
  }[];
  vehicles: {
    code: string;
    plate: string;
    status: string;
    credentials: ServerCredential[];
  }[];
  counts: { pumps: number; sensors: number; terminals: number; drivers: number; vehicles: number; credentials: number };
}

export interface OutboxOverview {
  cursor: { cursor: string; updated_at: number } | null;
  by_status: { status: string; 'số': number }[];
  recent: {
    id: number;
    idempotency_key: string;
    topic: string;
    status: string;
    attempts: number;
    last_error: string | null;
    created_at: number;
    sent_at: number | null;
  }[];
  terminal_sync: { state: string; 'số': number }[];
}

/** Một trụ cùng hai thiết bị của nó (bộ số, máy chấm công) trong `sync_overview`. */
export interface DeviceCard {
  id: number;
  name: string;
  enabled: number;
  sales_today: number;
  ml_today: number;
  sensor: { com_port: string | null; serial: number | null; /** chạy, lỗi, dừng, chưa rõ */ state: string; note: string };
  terminal: {
    id: string;
    host: string | null;
    port: number | null;
    reachable: boolean;
    synced: number;
    pending: number;
    failed: number;
    last_error: string | null;
  };
}

export interface LocalPerson {
  id: number;
  code: string;
  kind: 'driver' | 'vehicle';
  name: string;
  plate: string | null;
  status: string;
  updated_at: number;
  credentials: number;
  on_terminals: number;
  terminals_total: number;
  /** Số máy chấm công thật sự báo lỗi (không tính máy không kết nối được). */
  terminals_failed: number;
  /** Số máy đang không kết nối được mà người này còn chờ đẩy. */
  terminals_offline: number;
  on_server: boolean;
  /** Phương thức xác thực đang dùng, cách nhau dấu phẩy (card, face); không gồm vân tay vì là tuỳ chọn. */
  methods: string | null;
  /** Trạng thái của người này trên TỪNG máy chấm công (gộp hồ sơ, thẻ, mặt). */
  terminals: { terminal_id: string; state: 'synced' | 'pending' | 'failed'; done: number; total: number }[];
}

export interface LocalSale {
  id: number;
  pump_id: number;
  pump_name: string;
  pumped_ml: number;
  finished_at: number | null;
  driver_name: string;
  vehicle_name: string;
  plate: string | null;
  /** pending, sent, dead; null nếu chưa có dòng outbox */
  outbox_status: string | null;
  attempts: number | null;
  last_error: string | null;
  sent_at: number | null;
}

/** Kết quả `sync_overview`: dữ liệu local so với server và tình trạng thiết bị. */
export interface SyncOverview {
  check: Partial<CloudCheck> & { reachable: boolean };
  server_counts: { pumps: number; terminals: number; drivers: number; vehicles: number; credentials: number } | null;
  devices: DeviceCard[];
  local: {
    counts: {
      pumps: number;
      terminals: number;
      drivers: number;
      vehicles: number;
      credentials: number;
      sales: number;
      ml_total: number;
      sales_today: number;
      ml_today: number;
      active_sessions: number;
    };
    cursor: { cursor: string; updated_at: number } | null;
    outbox: { status: string; n: number }[];
    people: LocalPerson[];
    sales: LocalSale[];
  };
}

/** Một dòng đẩy xuống máy chấm công (`person_sync`). */
export interface TerminalSyncRow {
  terminal_id: string;
  pump_id: number;
  /** Đơn vị đồng bộ là người; thẻ và khuôn mặt không còn dòng riêng. */
  kind: 'party';
  ref_id: number;
  state: 'pending' | 'synced' | 'failed' | 'dead';
  desired_version: number;
  pushed_version: number;
  /** Dấu vân tay của trạng thái đã đẩy thành công; `null` là máy chưa nhận đủ hoặc cần đẩy lại. */
  pushed_fingerprint: string | null;
  attempts: number;
  last_error: string | null;
  updated_at: number;
  what: string;
}

/** Một dòng so sánh người, xe trên máy chấm công với danh mục của trạm (`terminal_directory`). */
export interface DirectoryRow {
  code: string;
  device_name: string | null;
  catalog_name: string | null;
  kind: 'driver' | 'vehicle' | null;
  device_cards: string[];
  faces: number;
  /** khop, thieu_tren_may (danh mục có, máy chưa), thua_tren_may (máy có, danh mục không), lech */
  status: 'khop' | 'thieu_tren_may' | 'thua_tren_may' | 'lech';
  diffs: string[];
}

export interface TerminalDirectory {
  terminal: string;
  host: string;
  users: number;
  cards: number;
  rows: DirectoryRow[];
}

/** Kết quả một bước đẩy hoặc gỡ người ở một máy chấm công. */
export interface StepOutcome {
  terminal: string;
  step: string;
  ok: boolean;
  error: string | null;
}
