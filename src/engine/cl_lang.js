// Local to clMain. An empty preference follows the VASU+ language at build time.
var vLangAuto = __AUTO_RU__, vLangPending = "", vLangPairs = Object.create(null), vLangFields = [];
function vRu() {
    var lang = cfg && cfg.vasu && cfg.vasu.lang;
    return lang === "ru" || (lang !== "en" && vLangAuto);
}
function vLangText(ruText, enText) {
    // Tables built once start in English so that identical Russian translations
    // (e.g. Health bar and Health bar fill) retain their distinct originals.
    if (vLangPairs && typeof enText === "string") {
        vLangPairs[enText] = ruText;
        return enText;
    }
    return vRu() ? ruText : enText;
}
function vLangInit() {
    function field(o, key, ruText, enText) {
        if (!o) return;
        if (enText === undefined) { enText = o[key]; ruText = vLangPairs[enText]; }
        if (typeof ruText === "string") vLangFields.push([o, key, ruText, enText]);
    }
    function columns(rows, keys) {
        rows.forEach(function (row) { keys.forEach(function (key) { field(row, key); }); });
    }
    // Only display fields. In particular, never traverse game IDs, track
    // metadata, user timers, commands or arbitrary text entered by a player.
    __TAB_NAMES__.forEach(function (t) { field(tabDef(t[0]), 1, t[1], t[2]); });
    columns(FEATS, ["n", "d"]);
    FEATS.forEach(function (f) { field(f.go, 1); });
    columns(GROUPS.concat(FONT_PLACES), ["label", "desc", "area"]);
    field(GROUP.actives, "label", "Активные предметы", "Active items");
    field(GROUP.actives, "desc", "Плитки активных предметов рядом со способностями", "The tiles of your active items, beside the abilities");
    columns(WIDGETS, ["name", "sec"]);
    field(WID.vasuNotice, "name", "Оповещение таймера", "Timer alert");
    field(WID.vasuNotice, "sec", "Оповещения", "Alerts");
    columns(DEF.sched, ["name"]);
    Object.keys(BUFFS).forEach(function (k) { field(BUFFS[k], "name"); });
    field(SIDES, "ally");
    field(MUS_SAMPLE, "title"); field(MUS_SAMPLE, "artist");
    [WARN_SOUNDS, RIM_PICKS, FADE_TARGETS, LINK_PARTS, THEMES, FONTS, KEY_GROUPS, OPEN_KEYS].forEach(function (rows) { columns(rows, [1]); });
    Object.keys(LINKS).forEach(function (id) { columns(LINKS[id], [0, 1, 2]); });
    columns(KEYBINDS, ["name", "desc"]);
    columns(PLAY_MODES.concat(QUEUE_MODES, [TAG_MODE]), ["ft", "fd"]);
    vLangPairs = null;
    vLangSync();
}
function vLangSync() {
    if (vLangPairs) return;
    var i = vRu() ? 2 : 3;
    vLangFields.forEach(function (x) { x[0][x[1]] = x[i]; });
    cfg.sched.forEach(function (e) {
        var d = e.src !== "you" && presetOf(e.id);
        if (d) e.name = d.name;
    });
    srch.idx = null;
}
function vLangLoaded() {
    // A click while the storage helper was starting must survive the first
    // load. saveSoon already defers the write until that load has completed.
    if (vLangPending) { cfg.vasu.lang = vLangPending; vLangPending = ""; }
}
function vSetLang(lang) {
    if ((lang !== "ru" && lang !== "en") || cfg.vasu.lang === lang) return false;
    var before = vRu();
    cfg.vasu.lang = lang;
    if (!store.loadedOnce) vLangPending = lang;
    saveSoon();
    if (vRu() === before) return false;
    vLangSync();
    mus.bigKey = "";
    musReset();
    // hudReopen rebuilds the page frame only. The separate move bar survives it.
    if (valid(ed.top)) { ed.top.DeleteAsync(0); buildTop(); }
    return true; // the header owns hudReopen() and scroll restoration
}
