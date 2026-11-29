// PC Wellbeing KWin script.
//
// KDE Plasma on Wayland gives normal apps no way to see the focused window,
// so this script tells the PC Wellbeing tracker over the session D-Bus which
// app has focus: right away when focus moves, and once a second so that a
// tracker started later, or a changed window title, catches up. A tracker
// that hears nothing for a few seconds knows the script stopped. Nothing is
// stored or sent anywhere else.

const BUS_NAME = 'io.github.soumadipmishra.PCWellbeing.KWin';
const OBJECT_PATH = '/io/github/soumadipmishra/PCWellbeing/KWin';
const INTERFACE = 'io.github.soumadipmishra.PCWellbeing.KWin1';
const HEARTBEAT_MS = 1000;
const MAX_TRANSIENT_DEPTH = 16;

// Every value is sent as a string, so the D-Bus signature is always ssss.
// app_id "" means no user window has focus.
const NO_FOCUS = ['', '', '', ''];
// The launcher, panels and KRunner show as the gray System row.
const SYSTEM_FOCUS = ['system', 'System', '', ''];
const SYSTEM_APPS = new Set(['org.kde.plasmashell', 'org.kde.krunner', 'plasmashell', 'krunner']);
const LOCK_SCREEN_APPS = new Set(['org.kde.kscreenlocker_greet', 'kscreenlocker_greet']);

// Dialogs (including portal file pickers) count for the app that opened them.
function rootWindow(win) {
    let root = win;
    for (let i = 0; i < MAX_TRANSIENT_DEPTH; i++) {
        const parent = root.transientFor;
        if (!parent)
            break;
        root = parent;
    }
    return root;
}

// The desktop file ID KWin matched the window to, like GNOME's app ID. With
// none, the window class stands in, as on GNOME, and the app shows in
// category Other. The class goes along as a fallback name.
function appIdentity(win) {
    const windowClass = win.resourceClass || win.resourceName || '';
    const desktopId = (win.desktopFileName || '').replace(/\.desktop$/, '');
    if (desktopId)
        return [desktopId, windowClass];
    const id = windowClass.toLowerCase() || 'unknown';
    return [id, windowClass || id];
}

function currentFocus() {
    const win = workspace.activeWindow;
    if (!win || win.deleted || win.desktopWindow || win.dock)
        return NO_FOCUS;
    if (win.appletPopup)
        return SYSTEM_FOCUS;

    const root = rootWindow(win);
    const [appId, windowClass] = appIdentity(root);
    if (LOCK_SCREEN_APPS.has(appId))
        return NO_FOCUS;
    if (SYSTEM_APPS.has(appId))
        return SYSTEM_FOCUS;
    const pid = root.pid > 0 ? String(root.pid) : '';
    return [appId, windowClass, pid, win.caption || ''];
}

function report() {
    const [appId, windowClass, pid, title] = currentFocus();
    // Fire and forget: with no tracker running the call just fails.
    callDBus(BUS_NAME, OBJECT_PATH, INTERFACE, 'SetFocus', appId, windowClass, pid, title);
}

workspace.windowActivated.connect(report);
const heartbeat = new QTimer();
heartbeat.interval = HEARTBEAT_MS;
heartbeat.timeout.connect(report);
heartbeat.start();
report();
