//! Extensible multi-locale string registry (English, French, Arabic with RTL) with English fallback.

use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Translator {
    active_locale: String,
    bundles: HashMap<String, HashMap<String, String>>,
}

impl Translator {
    pub fn new(locale: impl Into<String>) -> Self {
        let mut t = Self {
            active_locale: normalize_locale(&locale.into()).to_string(),
            bundles: HashMap::new(),
        };
        t.register_bundle(
            "en",
            [
                ("bar.start", "Start"),
                ("bar.search", "Search"),
                ("bar.weather", "Weather"),
                ("bar.desktop", "Desktop"),
                ("bar.central_pill", "Central Pill"),
                ("bar.watcher", "Watcher"),
                ("bar.watcher_active", "Watcher Active"),
                ("bar.qwen_ready", "Qwen3 AI · Ready"),
                ("bar.qwen_short", "Qwen3 AI"),
                ("start.subtitle", "Type to search apps or calculate · Esc closes"),
                ("start.explorer", "File Explorer"),
                ("start.explorer_sub", "Browse files"),
                ("start.taskmgr", "Task Manager"),
                ("start.taskmgr_sub", "Processes"),
                ("power.title", "Power Options"),
                ("power.subtitle", "Turn Off, Restart, Hibernate, or Custom Timer"),
                ("power.off", "Turn Off"),
                ("power.off_sub", "Shut down"),
                ("power.restart", "Restart"),
                ("power.restart_sub", "Reboot PC"),
                ("power.hibernate", "Hibernate"),
                ("power.hibernate_sub", "Save state"),
                ("power.cancel", "Cancel"),
                ("power.keep_running", "Keep running"),
                ("power.execute", "Execute now"),
                ("power.preset_sub", "Quick preset"),
                ("power.custom_sub", "Custom timer"),
                ("power.cancel_timer", "Cancel Timer"),
                ("power.stop_countdown", "Stop countdown"),
                ("taskmgr.title", "System Intelligence Center"),
                ("taskmgr.protected", "Critical Windows process"),
                ("taskmgr.sort_impact", "Impact"),
                ("taskmgr.sort_memory", "Memory"),
                ("taskmgr.sort_alerts", "Alerts"),
                ("taskmgr.startup", "Startup"),
                ("taskmgr.optimize", "Optimize"),
                ("taskmgr.explain_ai", "Explain AI"),
                ("taskmgr.smart_optimize", "Smart Optimize"),
                ("explorer.title", "File Explorer"),
                ("explorer.this_pc", "This PC"),
                ("explorer.all_disks", "All disks"),
                ("explorer.quick_folder", "Quick Folder"),
                ("explorer.folder", "Folder"),
                ("allapps.title", "All Apps (A–Z)"),
                ("allapps.clear", "Clear"),
                ("allapps.reset_filter", "Reset filter"),
                ("qs.title", "System Tray & Quick Settings"),
                ("qs.running", "running apps · Inline Wi-Fi & Bluetooth flyouts"),
                ("qs.active", "Active"),
                ("qs.minimized", "Minimized"),
                ("qs.wifi", "Wi-Fi"),
                ("qs.wifi_sub", "Inline flyout"),
                ("qs.bluetooth", "Bluetooth"),
                ("qs.bluetooth_sub", "Paired list"),
                ("qs.hidden_icons", "Hidden Icons"),
                ("qs.hidden_icons_sub", "Defender · Steam · Epic"),
                ("qs.sound", "Sound"),
                ("qs.sound_sub", "Volume & Mute"),
                ("tray.hidden_title", "Hidden Tray Icons"),
                ("tray.hidden_subtitle", "Click an icon to open or focus"),
                ("sound.title", "Sound & Volume"),
                ("sound.subtitle", "Master audio & UI sound effects"),
                ("sound.mute", "Mute / Unmute"),
                ("sound.vol_down", "Volume −10%"),
                ("sound.vol_up", "Volume +10%"),
                ("sound.settings", "Sound Settings"),
                ("qs.autohide", "Auto-Hide Orb"),
                ("qs.hide_orb", "Hide to Orb"),
                ("qs.layout", "Layout"),
                ("qs.layout_continuous", "Continuous"),
                ("qs.layout_floating", "Floating"),
                ("qs.layout_full", "Full Width"),
                ("qs.layout_left", "Left Aligned"),
                ("qs.theme", "Theme"),
                ("qs.theme_dark", "Dark"),
                ("qs.theme_light", "Light"),
                ("qs.theme_contrast", "Contrast"),
                ("qs.lang", "Language"),
                ("qs.autostart", "Run with Windows"),
                ("qs.replace_tb", "Replace Taskbar"),
                ("qs.mostate", "MoState™ Island"),
                ("qs.whoosh", "Whoosh SFX"),
                ("qs.power", "Power"),
                ("qs.power_sub", "Off · Restart · Timer"),
                ("qs.visi", "Visi Companion"),
                ("qs.visi_sub", "Optional side avatar"),
                ("qs.profile", "Profile"),
                ("qs.profile_sub", "Name & picture"),
                ("qs.exit", "Exit Redemption"),
                ("qs.exit_sub", "Restores taskbar"),
                ("wifi.title", "Wi-Fi Networks"),
                ("wifi.location", "Location"),
                ("wifi.settings", "Win Wi-Fi"),
                ("bt.title", "Bluetooth Devices"),
                ("bt.settings", "Pair / Settings"),
                ("profile.title", "User Profile"),
                ("profile.save", "Save Name"),
                ("profile.choose_pic", "Choose Picture"),
                ("profile.clear_pic", "Clear Picture"),
                ("ai.title", "Qwen3 Live Chat"),
                ("ai.send", "Send"),
                ("ai.explain_pc", "Explain PC"),
                ("ai.clear", "Clear"),
                ("ai.unload", "Unload AI"),
                ("ai.approve", "Approve"),
                ("weather.refresh", "Refresh Online"),
                ("weather.browser", "Open in Browser"),
                ("pill.focus_5", "5m Focus"),
                ("pill.focus_25", "25m Focus"),
                ("pill.pause", "Pause"),
                ("pill.resume", "Resume"),
                ("pill.clear", "Clear"),
            ],
        );
        t.register_bundle(
            "fr",
            [
                ("bar.start", "Démarrer"),
                ("bar.search", "Rechercher"),
                ("bar.weather", "Météo"),
                ("bar.desktop", "Bureau"),
                ("bar.central_pill", "Pilule centrale"),
                ("bar.watcher", "Moniteur"),
                ("bar.watcher_active", "Moniteur actif"),
                ("bar.qwen_ready", "Qwen3 IA · Prêt"),
                ("bar.qwen_short", "Qwen3 IA"),
                (
                    "start.subtitle",
                    "Tapez pour rechercher ou calculer · Échap ferme",
                ),
                ("start.explorer", "Explorateur"),
                ("start.explorer_sub", "Parcourir fichiers"),
                ("start.taskmgr", "Gestionnaire"),
                ("start.taskmgr_sub", "Processus"),
                ("power.title", "Alimentation"),
                (
                    "power.subtitle",
                    "Éteindre, Redémarrer, Veille prolongée ou Minuteur",
                ),
                ("power.off", "Éteindre"),
                ("power.off_sub", "Arrêter le PC"),
                ("power.restart", "Redémarrer"),
                ("power.restart_sub", "Relancer le PC"),
                ("power.hibernate", "Hiberner"),
                ("power.hibernate_sub", "Sauver la RAM"),
                ("power.cancel", "Annuler"),
                ("power.keep_running", "Rester actif"),
                ("power.execute", "Exécuter"),
                ("power.preset_sub", "Raccourci"),
                ("power.custom_sub", "Minuteur perso"),
                ("power.cancel_timer", "Annuler min."),
                ("power.stop_countdown", "Arrêter délai"),
                ("taskmgr.title", "Centre d'intelligence"),
                ("taskmgr.protected", "Processus Windows critique"),
                ("taskmgr.sort_impact", "Impact"),
                ("taskmgr.sort_memory", "Mémoire"),
                ("taskmgr.sort_alerts", "Alertes"),
                ("taskmgr.startup", "Démarrage"),
                ("taskmgr.optimize", "Optimiser"),
                ("taskmgr.explain_ai", "Expliquer IA"),
                ("taskmgr.smart_optimize", "Optimiser"),
                ("explorer.title", "Explorateur de fichiers"),
                ("explorer.this_pc", "Ce PC"),
                ("explorer.all_disks", "Tous disques"),
                ("explorer.quick_folder", "Accès rapide"),
                ("explorer.folder", "Dossier"),
                ("allapps.title", "Toutes les applis (A–Z)"),
                ("allapps.clear", "Effacer"),
                ("allapps.reset_filter", "Réinitialiser"),
                ("qs.title", "Zone système & Réglages"),
                ("qs.running", "applis ouvertes · Wi-Fi et Bluetooth intégrés"),
                ("qs.active", "Active"),
                ("qs.minimized", "Réduite"),
                ("qs.wifi", "Wi-Fi"),
                ("qs.wifi_sub", "Menu intégré"),
                ("qs.bluetooth", "Bluetooth"),
                ("qs.bluetooth_sub", "Appareils"),
                ("qs.hidden_icons", "Icônes cachées"),
                ("qs.hidden_icons_sub", "Defender · Steam · Epic"),
                ("qs.sound", "Son"),
                ("qs.sound_sub", "Volume et muet"),
                ("tray.hidden_title", "Icônes de la zone cachée"),
                ("tray.hidden_subtitle", "Cliquez pour ouvrir ou activer"),
                ("sound.title", "Son et Volume"),
                ("sound.subtitle", "Audio système et effets sonores"),
                ("sound.mute", "Muet / Activer"),
                ("sound.vol_down", "Volume −10%"),
                ("sound.vol_up", "Volume +10%"),
                ("sound.settings", "Paramètres son"),
                ("qs.autohide", "Orbe auto"),
                ("qs.hide_orb", "Réduire en orbe"),
                ("qs.layout", "Barre"),
                ("qs.layout_continuous", "Continue"),
                ("qs.layout_floating", "Îlots"),
                ("qs.layout_full", "Pleine largeur"),
                ("qs.layout_left", "À gauche"),
                ("qs.theme", "Thème"),
                ("qs.theme_dark", "Sombre"),
                ("qs.theme_light", "Clair"),
                ("qs.theme_contrast", "Contraste"),
                ("qs.lang", "Langue"),
                ("qs.autostart", "Lancer au démarr."),
                ("qs.replace_tb", "Rempl. barre"),
                ("qs.mostate", "Îlot MoState™"),
                ("qs.whoosh", "Son Whoosh"),
                ("qs.power", "Alimentation"),
                ("qs.power_sub", "Arrêt · Minuterie"),
                ("qs.visi", "Compagnon Visi"),
                ("qs.visi_sub", "Avatar latéral"),
                ("qs.profile", "Profil"),
                ("qs.profile_sub", "Nom et photo"),
                ("qs.exit", "Quitter"),
                ("qs.exit_sub", "Restaure la barre"),
                ("wifi.title", "Réseaux Wi-Fi"),
                ("wifi.location", "Position"),
                ("wifi.settings", "Param. Wi-Fi"),
                ("bt.title", "Appareils Bluetooth"),
                ("bt.settings", "Associer / Param."),
                ("profile.title", "Profil utilisateur"),
                ("profile.save", "Enregistrer"),
                ("profile.choose_pic", "Choisir image"),
                ("profile.clear_pic", "Effacer image"),
                ("ai.title", "Chat Qwen3 en direct"),
                ("ai.send", "Envoyer"),
                ("ai.explain_pc", "Analyser PC"),
                ("ai.clear", "Effacer"),
                ("ai.unload", "Libérer VRAM"),
                ("ai.approve", "Approuver"),
                ("weather.refresh", "Actualiser"),
                ("weather.browser", "Ouvrir navigateur"),
                ("pill.focus_5", "Focus 5 min"),
                ("pill.focus_25", "Focus 25 min"),
                ("pill.pause", "Pause"),
                ("pill.resume", "Reprendre"),
                ("pill.clear", "Effacer"),
            ],
        );
        t.register_bundle(
            "ar",
            [
                ("bar.start", "ابدأ"),
                ("bar.search", "بحث"),
                ("bar.weather", "الطقس"),
                ("bar.desktop", "سطح المكتب"),
                ("bar.central_pill", "الشريط الأوسط"),
                ("bar.watcher", "المراقب"),
                ("bar.watcher_active", "المراقب نشط"),
                ("bar.qwen_ready", "Qwen3 جاهز"),
                ("bar.qwen_short", "Qwen3 ذكاء"),
                ("start.subtitle", "اكتب للبحث عن التطبيقات أو الحساب · Esc للإغلاق"),
                ("start.explorer", "مستكشف الملفات"),
                ("start.explorer_sub", "تصفح الملفات"),
                ("start.taskmgr", "مدير المهام"),
                ("start.taskmgr_sub", "العمليات"),
                ("power.title", "خيارات الطاقة"),
                (
                    "power.subtitle",
                    "إيقاف التشغيل أو إعادة التشغيل أو السبات أو المؤقت",
                ),
                ("power.off", "إيقاف التشغيل"),
                ("power.off_sub", "إغلاق الجهاز"),
                ("power.restart", "إعادة التشغيل"),
                ("power.restart_sub", "إعادة تشغيل"),
                ("power.hibernate", "سبات عميق"),
                ("power.hibernate_sub", "حفظ الذاكرة"),
                ("power.cancel", "إلغاء"),
                ("power.keep_running", "البقاء قيد التشغيل"),
                ("power.execute", "تنفيذ الآن"),
                ("power.preset_sub", "اختيار سريع"),
                ("power.custom_sub", "مؤقت مخصص"),
                ("power.cancel_timer", "إلغاء المؤقت"),
                ("power.stop_countdown", "إيقاف العد"),
                ("taskmgr.title", "مركز ذكاء النظام"),
                ("taskmgr.protected", "عملية ويندوز حرجة"),
                ("taskmgr.sort_impact", "التأثير"),
                ("taskmgr.sort_memory", "الذاكرة"),
                ("taskmgr.sort_alerts", "التنبيهات"),
                ("taskmgr.startup", "بدء التشغيل"),
                ("taskmgr.optimize", "تحسين"),
                ("taskmgr.explain_ai", "شرح بالذكاء"),
                ("taskmgr.smart_optimize", "تحسين ذكي"),
                ("explorer.title", "مستكشف الملفات"),
                ("explorer.this_pc", "هذا الجهاز"),
                ("explorer.all_disks", "كل الأقراص"),
                ("explorer.quick_folder", "مجلد سريع"),
                ("explorer.folder", "مجلد"),
                ("allapps.title", "كل التطبيقات (أ–ي)"),
                ("allapps.clear", "مسح"),
                ("allapps.reset_filter", "إعادة التعيين"),
                ("qs.title", "الإعدادات السريعة"),
                ("qs.running", "تطبيقات مفتوحة · قوائم واي فاي وبلوتوث مباشرة"),
                ("qs.active", "نشط"),
                ("qs.minimized", "مصغّر"),
                ("qs.wifi", "واي فاي"),
                ("qs.wifi_sub", "قائمة مباشرة"),
                ("qs.bluetooth", "بلوتوث"),
                ("qs.bluetooth_sub", "الأجهزة"),
                ("qs.hidden_icons", "الأيقونات المخفية"),
                ("qs.hidden_icons_sub", "Defender · Steam · Epic"),
                ("qs.sound", "الصوت"),
                ("qs.sound_sub", "مستوى الصوت وكتم"),
                ("tray.hidden_title", "أيقونات النظام المخفية"),
                ("tray.hidden_subtitle", "اضغط على أي أيقونة لفتحها"),
                ("sound.title", "الصوت والمستوى"),
                ("sound.subtitle", "التحكم في الصوت والمؤثرات"),
                ("sound.mute", "كتم / تشغيل"),
                ("sound.vol_down", "خفض −10%"),
                ("sound.vol_up", "رفع +10%"),
                ("sound.settings", "إعدادات الصوت"),
                ("qs.autohide", "إخفاء تلقائي"),
                ("qs.hide_orb", "طي إلى الدائرة"),
                ("qs.layout", "التصميم"),
                ("qs.layout_continuous", "متصل"),
                ("qs.layout_floating", "منفصل"),
                ("qs.layout_full", "بعرض الشاشة"),
                ("qs.layout_left", "محاذاة يسار"),
                ("qs.theme", "المظهر"),
                ("qs.theme_dark", "داكن"),
                ("qs.theme_light", "فاتح"),
                ("qs.theme_contrast", "تباين عالٍ"),
                ("qs.lang", "اللغة"),
                ("qs.autostart", "تشغيل مع ويندوز"),
                ("qs.replace_tb", "استبدال الشريط"),
                ("qs.mostate", "جزيرة MoState™"),
                ("qs.whoosh", "صوت الحركة"),
                ("qs.power", "الطاقة"),
                ("qs.power_sub", "إيقاف · مؤقت"),
                ("qs.visi", "المساعد Visi"),
                ("qs.visi_sub", "شخصية جانبية"),
                ("qs.profile", "الحساب"),
                ("qs.profile_sub", "الاسم والصورة"),
                ("qs.exit", "خروج"),
                ("qs.exit_sub", "إرجاع الشريط"),
                ("wifi.title", "شبكات واي فاي"),
                ("wifi.location", "الموقع"),
                ("wifi.settings", "إعدادات Wi-Fi"),
                ("bt.title", "أجهزة بلوتوث"),
                ("bt.settings", "اقتران / إعدادات"),
                ("profile.title", "ملف المستخدم"),
                ("profile.save", "حفظ الاسم"),
                ("profile.choose_pic", "اختر صورة"),
                ("profile.clear_pic", "حذف الصورة"),
                ("ai.title", "محادثة Qwen3"),
                ("ai.send", "إرسال"),
                ("ai.explain_pc", "تحليل الجهاز"),
                ("ai.clear", "مسح"),
                ("ai.unload", "تفريغ الذاكرة"),
                ("ai.approve", "موافقة"),
                ("weather.refresh", "تحديث الآن"),
                ("weather.browser", "فتح بالمتصفح"),
                ("pill.focus_5", "تركيز 5 د"),
                ("pill.focus_25", "تركيز 25 د"),
                ("pill.pause", "إيقاف مؤقت"),
                ("pill.resume", "استئناف"),
                ("pill.clear", "مسح"),
            ],
        );
        t
    }

    pub fn active_locale(&self) -> &str {
        &self.active_locale
    }

    pub fn is_rtl(&self) -> bool {
        self.active_locale == "ar"
    }

    pub fn set_locale(&mut self, locale: impl Into<String>) {
        self.active_locale = normalize_locale(&locale.into()).to_string();
    }

    pub fn register_bundle<I, K, V>(&mut self, locale: impl Into<String>, entries: I)
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let map = self.bundles.entry(locale.into()).or_default();
        for (k, v) in entries {
            map.insert(k.into(), v.into());
        }
    }

    pub fn tr<'a>(&'a self, key: &'a str) -> &'a str {
        if let Some(val) = self.bundles.get(&self.active_locale).and_then(|b| b.get(key)) {
            return val.as_str();
        }
        if let Some(val) = self.bundles.get("en").and_then(|b| b.get(key)) {
            return val.as_str();
        }
        key
    }
}

pub fn normalize_locale(code: &str) -> &'static str {
    match code.trim().to_ascii_lowercase().as_str() {
        "fr" | "fr-fr" | "fr-ca" | "french" | "français" => "fr",
        "ar" | "ar-sa" | "ar-ma" | "ar-eg" | "ar-ae" | "arabic" | "العربية" => "ar",
        _ => "en",
    }
}

pub fn cycle_locale(current: &str) -> &'static str {
    match normalize_locale(current) {
        "en" => "fr",
        "fr" => "ar",
        _ => "en",
    }
}

pub fn locale_display_name(code: &str) -> &'static str {
    match normalize_locale(code) {
        "fr" => "Français",
        "ar" => "العربية",
        _ => "English",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_active_locale_with_english_and_key_fallback() {
        let mut t = Translator::new("fr");
        t.register_bundle("fr", [("custom.greeting", "Bonjour")]);

        assert_eq!(t.tr("custom.greeting"), "Bonjour");
        assert_eq!(t.tr("bar.search"), "Rechercher");
        assert_eq!(t.tr("unknown.key"), "unknown.key");
        assert!(!t.is_rtl());
    }

    #[test]
    fn french_and_arabic_bundles_and_cycling_work() {
        let fr = Translator::new("fr");
        assert_eq!(fr.tr("power.off"), "Éteindre");
        assert_eq!(fr.tr("qs.lang"), "Langue");
        assert!(!fr.is_rtl());

        let ar = Translator::new("ar");
        assert_eq!(ar.tr("power.title"), "خيارات الطاقة");
        assert_eq!(ar.tr("qs.lang"), "اللغة");
        assert!(ar.is_rtl());

        assert_eq!(cycle_locale("en"), "fr");
        assert_eq!(cycle_locale("fr"), "ar");
        assert_eq!(cycle_locale("ar"), "en");
        assert_eq!(locale_display_name("fr"), "Français");
        assert_eq!(locale_display_name("ar"), "العربية");
    }
}
