import { computed } from "vue";
import { useSettingsStore } from "@/stores";

export type LangCode =
  | "zh-CN" | "zh-TW" | "en" | "fr" | "de" | "es" | "pt" | "it" | "nl" | "pl"
  | "ru" | "tr" | "ja" | "ko" | "vi" | "th" | "id" | "hi";

export const LANGUAGES: { code: LangCode; label: string }[] = [
  { code: "zh-CN", label: "简体中文" },
  { code: "zh-TW", label: "繁體中文" },
  { code: "en", label: "English" },
  { code: "fr", label: "Français" },
  { code: "de", label: "Deutsch" },
  { code: "es", label: "Español" },
  { code: "pt", label: "Português" },
  { code: "it", label: "Italiano" },
  { code: "nl", label: "Nederlands" },
  { code: "pl", label: "Polski" },
  { code: "ru", label: "Русский" },
  { code: "tr", label: "Türkçe" },
  { code: "ja", label: "日本語" },
  { code: "ko", label: "한국어" },
  { code: "vi", label: "Tiếng Việt" },
  { code: "th", label: "ไทย" },
  { code: "id", label: "Bahasa Indonesia" },
  { code: "hi", label: "हिन्दी" },
];

type Dict = Record<string, string>;

const zhCN: Dict = {
  "nav.general": "常规",
  "nav.panels": "面板与分类",
  "nav.invoke": "呼出方式",
  "nav.appearance": "外观 / 皮肤",
  "nav.search": "搜索",
  "nav.data": "数据",
  "nav.about": "关于",
  "general.title": "常规",
  "general.language": "界面语言",
  "general.languageHint": "支持 18 种语言，切换后立即生效。",
  "general.autostart": "开机启动",
  "general.launchOn": "打开项目的方式",
  "general.singleClick": "单击",
  "general.doubleClick": "双击",
  "general.pageNav": "页面导航位置",
  "panel.searchPlaceholder": "搜索应用、文件或网址...",
  "menu.skin": "皮肤",
  "menu.settings": "设置",
  "menu.about": "关于",
  "menu.quit": "退出",
  "theme.light": "浅色",
  "theme.dark": "深色",
  "theme.system": "跟随",
};

const MESSAGES: Record<LangCode, Dict> = {
  "zh-CN": zhCN,
  "zh-TW": {
    "nav.general": "一般", "nav.panels": "面板與分類", "nav.invoke": "呼出方式", "nav.appearance": "外觀 / 桌布", "nav.search": "搜尋", "nav.data": "資料", "nav.about": "關於",
    "general.title": "一般", "general.language": "介面語言", "general.languageHint": "支援 18 種語言，切換後立即生效。", "general.autostart": "開機啟動", "general.launchOn": "開啟項目的方式", "general.singleClick": "單擊", "general.doubleClick": "雙擊", "general.pageNav": "頁面導覽位置",
    "panel.searchPlaceholder": "搜尋應用程式、檔案或網址...", "menu.skin": "外觀", "menu.settings": "設定", "menu.about": "關於", "menu.quit": "結束", "theme.light": "淺色", "theme.dark": "深色", "theme.system": "跟隨系統",
  },
  en: {
    "nav.general": "General", "nav.panels": "Panels & Groups", "nav.invoke": "Triggers", "nav.appearance": "Appearance", "nav.search": "Search", "nav.data": "Data", "nav.about": "About",
    "general.title": "General", "general.language": "Interface Language", "general.languageHint": "18 languages supported. Takes effect immediately.", "general.autostart": "Launch at Startup", "general.launchOn": "Open Items With", "general.singleClick": "Single Click", "general.doubleClick": "Double Click", "general.pageNav": "Navigation Position",
    "panel.searchPlaceholder": "Search apps, files or URLs...", "menu.skin": "Appearance", "menu.settings": "Settings", "menu.about": "About", "menu.quit": "Quit", "theme.light": "Light", "theme.dark": "Dark", "theme.system": "System",
  },
  fr: {
    "nav.general": "Général", "nav.panels": "Panneaux & Groupes", "nav.invoke": "Déclencheurs", "nav.appearance": "Apparence", "nav.search": "Recherche", "nav.data": "Données", "nav.about": "À propos",
    "general.title": "Général", "general.language": "Langue de l'interface", "general.languageHint": "18 langues disponibles. Effet immédiat.", "general.autostart": "Lancer au démarrage", "general.launchOn": "Ouvrir les éléments avec", "general.singleClick": "Clic simple", "general.doubleClick": "Double clic", "general.pageNav": "Position de navigation",
    "panel.searchPlaceholder": "Rechercher applis, fichiers ou URL...", "menu.skin": "Apparence", "menu.settings": "Paramètres", "menu.about": "À propos", "menu.quit": "Quitter", "theme.light": "Clair", "theme.dark": "Sombre", "theme.system": "Système",
  },
  de: {
    "nav.general": "Allgemein", "nav.panels": "Panels & Gruppen", "nav.invoke": "Auslöser", "nav.appearance": "Darstellung", "nav.search": "Suche", "nav.data": "Daten", "nav.about": "Info",
    "general.title": "Allgemein", "general.language": "Sprache der Oberfläche", "general.languageHint": "18 Sprachen verfügbar. Sofort wirksam.", "general.autostart": "Mit Windows starten", "general.launchOn": "Elemente öffnen mit", "general.singleClick": "Einfacher Klick", "general.doubleClick": "Doppelklick", "general.pageNav": "Navigationsposition",
    "panel.searchPlaceholder": "Apps, Dateien oder URLs suchen...", "menu.skin": "Darstellung", "menu.settings": "Einstellungen", "menu.about": "Info", "menu.quit": "Beenden", "theme.light": "Hell", "theme.dark": "Dunkel", "theme.system": "System",
  },
  es: {
    "nav.general": "General", "nav.panels": "Paneles y grupos", "nav.invoke": "Activación", "nav.appearance": "Apariencia", "nav.search": "Buscar", "nav.data": "Datos", "nav.about": "Acerca de",
    "general.title": "General", "general.language": "Idioma de la interfaz", "general.languageHint": "18 idiomas disponibles. Efecto inmediato.", "general.autostart": "Iniciar con Windows", "general.launchOn": "Abrir elementos con", "general.singleClick": "Clic simple", "general.doubleClick": "Doble clic", "general.pageNav": "Posición de navegación",
    "panel.searchPlaceholder": "Buscar apps, archivos o URL...", "menu.skin": "Apariencia", "menu.settings": "Configuración", "menu.about": "Acerca de", "menu.quit": "Salir", "theme.light": "Claro", "theme.dark": "Oscuro", "theme.system": "Sistema",
  },
  pt: {
    "nav.general": "Geral", "nav.panels": "Painéis e grupos", "nav.invoke": "Acionamento", "nav.appearance": "Aparência", "nav.search": "Pesquisa", "nav.data": "Dados", "nav.about": "Sobre",
    "general.title": "Geral", "general.language": "Idioma da interface", "general.languageHint": "18 idiomas disponíveis. Efeito imediato.", "general.autostart": "Iniciar com o Windows", "general.launchOn": "Abrir itens com", "general.singleClick": "Clique simples", "general.doubleClick": "Clique duplo", "general.pageNav": "Posição da navegação",
    "panel.searchPlaceholder": "Pesquisar apps, arquivos ou URLs...", "menu.skin": "Aparência", "menu.settings": "Configurações", "menu.about": "Sobre", "menu.quit": "Sair", "theme.light": "Claro", "theme.dark": "Escuro", "theme.system": "Sistema",
  },
  it: {
    "nav.general": "Generale", "nav.panels": "Pannelli e gruppi", "nav.invoke": "Attivazione", "nav.appearance": "Aspetto", "nav.search": "Ricerca", "nav.data": "Dati", "nav.about": "Informazioni",
    "general.title": "Generale", "general.language": "Lingua interfaccia", "general.languageHint": "18 lingue supportate. Effetto immediato.", "general.autostart": "Avvia con Windows", "general.launchOn": "Apri elementi con", "general.singleClick": "Clic singolo", "general.doubleClick": "Doppio clic", "general.pageNav": "Posizione navigazione",
    "panel.searchPlaceholder": "Cerca app, file o URL...", "menu.skin": "Aspetto", "menu.settings": "Impostazioni", "menu.about": "Info", "menu.quit": "Esci", "theme.light": "Chiaro", "theme.dark": "Scuro", "theme.system": "Sistema",
  },
  nl: {
    "nav.general": "Algemeen", "nav.panels": "Panelen en groepen", "nav.invoke": "Activering", "nav.appearance": "Uiterlijk", "nav.search": "Zoeken", "nav.data": "Gegevens", "nav.about": "Over",
    "general.title": "Algemeen", "general.language": "Interfacetaal", "general.languageHint": "18 talen beschikbaar. Direct van kracht.", "general.autostart": "Starten met Windows", "general.launchOn": "Items openen met", "general.singleClick": "Enkele klik", "general.doubleClick": "Dubbelklik", "general.pageNav": "Positie navigatie",
    "panel.searchPlaceholder": "Apps, bestanden of URL's zoeken...", "menu.skin": "Uiterlijk", "menu.settings": "Instellingen", "menu.about": "Over", "menu.quit": "Afsluiten", "theme.light": "Licht", "theme.dark": "Donker", "theme.system": "Systeem",
  },
  pl: {
    "nav.general": "Ogólne", "nav.panels": "Panele i grupy", "nav.invoke": "Wywoływanie", "nav.appearance": "Wygląd", "nav.search": "Wyszukiwanie", "nav.data": "Dane", "nav.about": "O programie",
    "general.title": "Ogólne", "general.language": "Język interfejsu", "general.languageHint": "Obsługa 18 języków. Zmiana działa od razu.", "general.autostart": "Uruchamiaj z systemem", "general.launchOn": "Otwieranie elementów", "general.singleClick": "Pojedyncze kliknięcie", "general.doubleClick": "Podwójne kliknięcie", "general.pageNav": "Położenie nawigacji",
    "panel.searchPlaceholder": "Szukaj aplikacji, plików lub adresów URL...", "menu.skin": "Wygląd", "menu.settings": "Ustawienia", "menu.about": "O programie", "menu.quit": "Zakończ", "theme.light": "Jasny", "theme.dark": "Ciemny", "theme.system": "Systemowy",
  },
  ru: {
    "nav.general": "Основные", "nav.panels": "Панели и группы", "nav.invoke": "Вызов панели", "nav.appearance": "Внешний вид", "nav.search": "Поиск", "nav.data": "Данные", "nav.about": "О программе",
    "general.title": "Основные", "general.language": "Язык интерфейса", "general.languageHint": "Поддерживается 18 языков. Применяется сразу.", "general.autostart": "Запуск с Windows", "general.launchOn": "Открытие элементов", "general.singleClick": "Одинарный клик", "general.doubleClick": "Двойной клик", "general.pageNav": "Позиция навигации",
    "panel.searchPlaceholder": "Поиск приложений, файлов и URL...", "menu.skin": "Оформление", "menu.settings": "Настройки", "menu.about": "О программе", "menu.quit": "Выход", "theme.light": "Светлая", "theme.dark": "Тёмная", "theme.system": "Системная",
  },
  tr: {
    "nav.general": "Genel", "nav.panels": "Paneller ve gruplar", "nav.invoke": "Çağırma", "nav.appearance": "Görünüm", "nav.search": "Arama", "nav.data": "Veri", "nav.about": "Hakkında",
    "general.title": "Genel", "general.language": "Arayüz dili", "general.languageHint": "18 dil desteklenir. Hemen uygulanır.", "general.autostart": "Windows ile başlat", "general.launchOn": "Öğeleri açma yöntemi", "general.singleClick": "Tek tık", "general.doubleClick": "Çift tık", "general.pageNav": "Gezinme konumu",
    "panel.searchPlaceholder": "Uygulama, dosya veya URL ara...", "menu.skin": "Görünüm", "menu.settings": "Ayarlar", "menu.about": "Hakkında", "menu.quit": "Çıkış", "theme.light": "Açık", "theme.dark": "Koyu", "theme.system": "Sistem",
  },
  ja: {
    "nav.general": "一般", "nav.panels": "パネルとグループ", "nav.invoke": "呼び出し", "nav.appearance": "外観 / スキン", "nav.search": "検索", "nav.data": "データ", "nav.about": "バージョン情報",
    "general.title": "一般", "general.language": "表示言語", "general.languageHint": "18言語に対応。切り替えると即時反映されます。", "general.autostart": "スタートアップ起動", "general.launchOn": "項目の起動方法", "general.singleClick": "シングルクリック", "general.doubleClick": "ダブルクリック", "general.pageNav": "ナビゲーション位置",
    "panel.searchPlaceholder": "アプリ・ファイル・URLを検索...", "menu.skin": "外観", "menu.settings": "設定", "menu.about": "情報", "menu.quit": "終了", "theme.light": "ライト", "theme.dark": "ダーク", "theme.system": "システムに従う",
  },
  ko: {
    "nav.general": "일반", "nav.panels": "패널 및 그룹", "nav.invoke": "호출 방식", "nav.appearance": "외관 / 스킨", "nav.search": "검색", "nav.data": "데이터", "nav.about": "정보",
    "general.title": "일반", "general.language": "인터페이스 언어", "general.languageHint": "18개 언어를 지원하며 즉시 적용됩니다.", "general.autostart": "시작 시 자동 실행", "general.launchOn": "항목 열기 방식", "general.singleClick": "한 번 클릭", "general.doubleClick": "더블 클릭", "general.pageNav": "탐색 위치",
    "panel.searchPlaceholder": "앱, 파일 또는 URL 검색...", "menu.skin": "외관", "menu.settings": "설정", "menu.about": "정보", "menu.quit": "종료", "theme.light": "라이트", "theme.dark": "다크", "theme.system": "시스템",
  },
  vi: {
    "nav.general": "Chung", "nav.panels": "Bảng & nhóm", "nav.invoke": "Kích hoạt", "nav.appearance": "Giao diện", "nav.search": "Tìm kiếm", "nav.data": "Dữ liệu", "nav.about": "Giới thiệu",
    "general.title": "Chung", "general.language": "Ngôn ngữ giao diện", "general.languageHint": "Hỗ trợ 18 ngôn ngữ. Áp dụng ngay.", "general.autostart": "Khởi động cùng Windows", "general.launchOn": "Mở mục bằng", "general.singleClick": "Nhấp một lần", "general.doubleClick": "Nhấp đúp", "general.pageNav": "Vị trí điều hướng",
    "panel.searchPlaceholder": "Tìm ứng dụng, tệp hoặc URL...", "menu.skin": "Giao diện", "menu.settings": "Cài đặt", "menu.about": "Giới thiệu", "menu.quit": "Thoát", "theme.light": "Sáng", "theme.dark": "Tối", "theme.system": "Theo hệ thống",
  },
  th: {
    "nav.general": "ทั่วไป", "nav.panels": "แผงและกลุ่ม", "nav.invoke": "การเรียกใช้", "nav.appearance": "รูปลักษณ์", "nav.search": "ค้นหา", "nav.data": "ข้อมูล", "nav.about": "เกี่ยวกับ",
    "general.title": "ทั่วไป", "general.language": "ภาษาของอินเทอร์เฟซ", "general.languageHint": "รองรับ 18 ภาษา มีผลทันที", "general.autostart": "เปิดพร้อม Windows", "general.launchOn": "วิธีเปิดรายการ", "general.singleClick": "คลิกเดียว", "general.doubleClick": "ดับเบิลคลิก", "general.pageNav": "ตำแหน่งการนำทาง",
    "panel.searchPlaceholder": "ค้นหาแอป ไฟล์ หรือ URL...", "menu.skin": "รูปลักษณ์", "menu.settings": "การตั้งค่า", "menu.about": "เกี่ยวกับ", "menu.quit": "ออก", "theme.light": "สว่าง", "theme.dark": "มืด", "theme.system": "ตามระบบ",
  },
  id: {
    "nav.general": "Umum", "nav.panels": "Panel & grup", "nav.invoke": "Pemicu", "nav.appearance": "Tampilan", "nav.search": "Pencarian", "nav.data": "Data", "nav.about": "Tentang",
    "general.title": "Umum", "general.language": "Bahasa antarmuka", "general.languageHint": "Mendukung 18 bahasa. Langsung berlaku.", "general.autostart": "Jalankan saat Windows dimulai", "general.launchOn": "Buka item dengan", "general.singleClick": "Klik tunggal", "general.doubleClick": "Klik ganda", "general.pageNav": "Posisi navigasi",
    "panel.searchPlaceholder": "Cari aplikasi, file, atau URL...", "menu.skin": "Tampilan", "menu.settings": "Pengaturan", "menu.about": "Tentang", "menu.quit": "Keluar", "theme.light": "Terang", "theme.dark": "Gelap", "theme.system": "Ikuti sistem",
  },
  hi: {
    "nav.general": "सामान्य", "nav.panels": "पैनल और समूह", "nav.invoke": "खोलने का तरीका", "nav.appearance": "रूप-रंग", "nav.search": "खोज", "nav.data": "डेटा", "nav.about": "परिचय",
    "general.title": "सामान्य", "general.language": "इंटरफ़ेस भाषा", "general.languageHint": "18 भाषाएँ समर्थित हैं। तुरंत लागू होता है।", "general.autostart": "Windows के साथ शुरू करें", "general.launchOn": "आइटम खोलने का तरीका", "general.singleClick": "एक क्लिक", "general.doubleClick": "डबल क्लिक", "general.pageNav": "नेविगेशन स्थान",
    "panel.searchPlaceholder": "ऐप्स, फ़ाइलें या URL खोजें...", "menu.skin": "रूप-रंग", "menu.settings": "सेटिंग्स", "menu.about": "परिचय", "menu.quit": "बाहर निकलें", "theme.light": "लाइट", "theme.dark": "डार्क", "theme.system": "सिस्टम",
  },
};

// 界面长句词典：src/locales/<代码>.json，键为中文原文，值为该语言译文。缺失时回退到中文原文。
const LOCALE_FILES = import.meta.glob<Dict>("../locales/*.json", { eager: true, import: "default" });
const LOCALES: Partial<Record<LangCode, Dict>> = {};
for (const [path, dict] of Object.entries(LOCALE_FILES)) {
  const code = path.split("/").pop()?.replace(".json", "") as LangCode | undefined;
  if (code) LOCALES[code] = dict;
}

export function useI18n() {
  const settingsStore = useSettingsStore();
  const lang = computed<LangCode>(() => {
    const raw = settingsStore.settings?.general.language as LangCode | undefined;
    return raw && raw in MESSAGES ? raw : "zh-CN";
  });
  // t("有 {count} 个项目", { count: 3 })；键不存在时返回键本身（中文原文）
  function t(key: string, params?: Record<string, string | number>): string {
    const text = LOCALES[lang.value]?.[key] ?? MESSAGES[lang.value]?.[key] ?? zhCN[key] ?? key;
    if (!params) return text;
    return text.replace(/\{(\w+)\}/g, (_, name: string) => String(params[name] ?? `{${name}}`));
  }
  return { lang, t, LANGUAGES };
}
