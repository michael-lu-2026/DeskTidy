// Auto-generated tray string table from src/locales. Do not edit by hand.
use std::collections::HashMap;
use std::sync::OnceLock;

fn table() -> &'static HashMap<&'static str, HashMap<&'static str, &'static str>> {
    static CELL: OnceLock<HashMap<&'static str, HashMap<&'static str, &'static str>>> = OnceLock::new();
    CELL.get_or_init(|| {
        let mut root = HashMap::new();
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Panel anzeigen");
            m.insert("隐藏面板", "Panel ausblenden");
            m.insert("悬浮窗", "Schwebekugel");
            m.insert("设置…", "Einstellungen…");
            m.insert("开机启动", "Mit Windows starten");
            m.insert("退出", "Beenden");
            m.insert("显示悬浮球", "Schwebekugel anzeigen");
            m.insert("恢复桌面图标", "Desktopsymbole wiederherstellen");
            root.insert("de", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Show Panel");
            m.insert("隐藏面板", "Hide Panel");
            m.insert("悬浮窗", "Floater");
            m.insert("设置…", "Settings…");
            m.insert("开机启动", "Launch at Startup");
            m.insert("退出", "Exit");
            m.insert("显示悬浮球", "Show Floater");
            m.insert("恢复桌面图标", "Restore Desktop Icons");
            root.insert("en", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Mostrar panel");
            m.insert("隐藏面板", "Ocultar panel");
            m.insert("悬浮窗", "Flotante");
            m.insert("设置…", "Configuración…");
            m.insert("开机启动", "Iniciar con el sistema");
            m.insert("退出", "Salir");
            m.insert("显示悬浮球", "Mostrar flotante");
            m.insert("恢复桌面图标", "Restaurar iconos del escritorio");
            root.insert("es", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Afficher le panneau");
            m.insert("隐藏面板", "Masquer le panneau");
            m.insert("悬浮窗", "Flottant");
            m.insert("设置…", "Paramètres…");
            m.insert("开机启动", "Lancer au démarrage");
            m.insert("退出", "Quitter");
            m.insert("显示悬浮球", "Afficher le flottant");
            m.insert("恢复桌面图标", "Restaurer les icônes du bureau");
            root.insert("fr", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "पैनल दिखाएँ");
            m.insert("隐藏面板", "पैनल छिपाएँ");
            m.insert("悬浮窗", "फ्लोटर");
            m.insert("设置…", "सेटिंग्स…");
            m.insert("开机启动", "स्टार्टअप पर चलाएँ");
            m.insert("退出", "बाहर निकलें");
            m.insert("显示悬浮球", "फ्लोटर दिखाएँ");
            m.insert("恢复桌面图标", "डेस्कटॉप आइकन पुनर्स्थापित करें");
            root.insert("hi", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Tampilkan panel");
            m.insert("隐藏面板", "Sembunyikan panel");
            m.insert("悬浮窗", "Jendela mengambang");
            m.insert("设置…", "Pengaturan…");
            m.insert("开机启动", "Jalankan saat startup");
            m.insert("退出", "Keluar");
            m.insert("显示悬浮球", "Tampilkan floater");
            m.insert("恢复桌面图标", "Pulihkan ikon desktop");
            root.insert("id", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Mostra pannello");
            m.insert("隐藏面板", "Nascondi pannello");
            m.insert("悬浮窗", "Sfera flottante");
            m.insert("设置…", "Impostazioni…");
            m.insert("开机启动", "Avvia all’avvio");
            m.insert("退出", "Esci");
            m.insert("显示悬浮球", "Mostra sfera flottante");
            m.insert("恢复桌面图标", "Ripristina icone del desktop");
            root.insert("it", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "パネルを表示");
            m.insert("隐藏面板", "パネルを隠す");
            m.insert("悬浮窗", "フローティング");
            m.insert("设置…", "設定…");
            m.insert("开机启动", "スタートアップで起動");
            m.insert("退出", "終了");
            m.insert("显示悬浮球", "フローティングを表示");
            m.insert("恢复桌面图标", "デスクトップアイコンを復元");
            root.insert("ja", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "패널 표시");
            m.insert("隐藏面板", "패널 숨기기");
            m.insert("悬浮窗", "플로팅 창");
            m.insert("设置…", "설정…");
            m.insert("开机启动", "시작 시 실행");
            m.insert("退出", "종료");
            m.insert("显示悬浮球", "플로터 표시");
            m.insert("恢复桌面图标", "바탕 화면 아이콘 복원");
            root.insert("ko", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Paneel tonen");
            m.insert("隐藏面板", "Paneel verbergen");
            m.insert("悬浮窗", "Zwevend venster");
            m.insert("设置…", "Instellingen…");
            m.insert("开机启动", "Starten bij opstarten");
            m.insert("退出", "Afsluiten");
            m.insert("显示悬浮球", "Zwevend venster tonen");
            m.insert("恢复桌面图标", "Bureaubladpictogrammen herstellen");
            root.insert("nl", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Pokaż panel");
            m.insert("隐藏面板", "Ukryj panel");
            m.insert("悬浮窗", "Pływające okno");
            m.insert("设置…", "Ustawienia…");
            m.insert("开机启动", "Uruchom przy starcie");
            m.insert("退出", "Zakończ");
            m.insert("显示悬浮球", "Pokaż pływające okno");
            m.insert("恢复桌面图标", "Przywróć ikony pulpitu");
            root.insert("pl", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Mostrar painel");
            m.insert("隐藏面板", "Ocultar painel");
            m.insert("悬浮窗", "Flutuante");
            m.insert("设置…", "Definições…");
            m.insert("开机启动", "Iniciar com o sistema");
            m.insert("退出", "Sair");
            m.insert("显示悬浮球", "Mostrar flutuante");
            m.insert("恢复桌面图标", "Restaurar ícones da área de trabalho");
            root.insert("pt", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Показать панель");
            m.insert("隐藏面板", "Скрыть панель");
            m.insert("悬浮窗", "Плавающее окно");
            m.insert("设置…", "Параметры…");
            m.insert("开机启动", "Запуск при старте");
            m.insert("退出", "Выход");
            m.insert("显示悬浮球", "Показать плавающий шар");
            m.insert("恢复桌面图标", "Восстановить значки рабочего стола");
            root.insert("ru", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "แสดงแผง");
            m.insert("隐藏面板", "ซ่อนแผง");
            m.insert("悬浮窗", "หน้าต่างลอย");
            m.insert("设置…", "การตั้งค่า…");
            m.insert("开机启动", "เปิดตอนเริ่มระบบ");
            m.insert("退出", "ออก");
            m.insert("显示悬浮球", "แสดงหน้าต่างลอย");
            m.insert("恢复桌面图标", "คืนไอคอนเดสก์ท็อป");
            root.insert("th", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Paneli göster");
            m.insert("隐藏面板", "Paneli gizle");
            m.insert("悬浮窗", "Yüzen pencere");
            m.insert("设置…", "Ayarlar…");
            m.insert("开机启动", "Başlangıçta çalıştır");
            m.insert("退出", "Çıkış");
            m.insert("显示悬浮球", "Yüzen topu göster");
            m.insert("恢复桌面图标", "Masaüstü simgelerini geri yükle");
            root.insert("tr", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "Hiện bảng");
            m.insert("隐藏面板", "Ẩn bảng");
            m.insert("悬浮窗", "Cửa sổ nổi");
            m.insert("设置…", "Cài đặt…");
            m.insert("开机启动", "Chạy khi khởi động");
            m.insert("退出", "Thoát");
            m.insert("显示悬浮球", "Hiện cửa sổ nổi");
            m.insert("恢复桌面图标", "Khôi phục biểu tượng màn hình");
            root.insert("vi", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "显示面板");
            m.insert("隐藏面板", "隐藏面板");
            m.insert("悬浮窗", "悬浮窗");
            m.insert("设置…", "设置…");
            m.insert("开机启动", "开机启动");
            m.insert("退出", "退出");
            m.insert("显示悬浮球", "显示悬浮球");
            m.insert("恢复桌面图标", "恢复桌面图标");
            root.insert("zh-CN", m);
        }
        {
            let mut m = HashMap::new();
            m.insert("显示面板", "顯示面板");
            m.insert("隐藏面板", "隱藏面板");
            m.insert("悬浮窗", "懸浮窗");
            m.insert("设置…", "設定…");
            m.insert("开机启动", "開機啟動");
            m.insert("退出", "結束");
            m.insert("显示悬浮球", "顯示懸浮球");
            m.insert("恢复桌面图标", "恢復桌面圖示");
            root.insert("zh-TW", m);
        }
        root
    })
}

pub fn t(lang: &str, key: &str) -> String {
    table()
        .get(lang)
        .and_then(|m| m.get(key).copied())
        .or_else(|| table().get("en").and_then(|m| m.get(key).copied()))
        .or_else(|| table().get("zh-CN").and_then(|m| m.get(key).copied()))
        .unwrap_or(key)
        .to_string()
}
