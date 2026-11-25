// PC Wellbeing Shell extension.
//
// GNOME on Wayland gives normal apps no way to see the focused window, so
// this extension answers one question over the session D-Bus: which app has
// focus right now. The PC Wellbeing tracker polls GetFocus about once a
// second. Nothing is stored or sent anywhere else.

import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const BUS_NAME = 'io.github.soumadip_mishra.PCWellbeing.Shell';
const OBJECT_PATH = '/io/github/soumadip_mishra/PCWellbeing/Shell';
const INTERFACE_VERSION = 1;

const INTERFACE_XML = `
<node>
  <interface name="io.github.soumadip_mishra.PCWellbeing.Shell1">
    <method name="GetFocus">
      <arg type="s" name="app_id" direction="out"/>
      <arg type="s" name="app_name" direction="out"/>
      <arg type="u" name="pid" direction="out"/>
      <arg type="s" name="title" direction="out"/>
    </method>
    <property name="Version" type="u" access="read"/>
  </interface>
</node>`;

// app_id "" means no user window has focus.
const NO_FOCUS = ['', '', 0, ''];
// Overview and app grid time shows as the gray System row.
const SYSTEM_FOCUS = ['system', 'System', 0, ''];
const IGNORED_WINDOW_TYPES = new Set([Meta.WindowType.DESKTOP, Meta.WindowType.DOCK]);
const MAX_TRANSIENT_DEPTH = 16;

// Dialogs (including portal file pickers) count for the app that opened them.
function rootWindow(win) {
    let root = win;
    for (let i = 0; i < MAX_TRANSIENT_DEPTH; i++) {
        const parent = root.get_transient_for();
        if (!parent)
            break;
        root = parent;
    }
    return root;
}

function appIdentity(win) {
    const app = Shell.WindowTracker.get_default().get_window_app(win);
    if (app && !app.is_window_backed()) {
        const id = app.get_id().replace(/\.desktop$/, '');
        return [id, app.get_name() || id];
    }
    // No .desktop file: fall back to the window class, category Other.
    const wmClass = win.get_wm_class() || win.get_gtk_application_id() || 'unknown';
    return [wmClass.toLowerCase(), wmClass];
}

class FocusService {
    get Version() {
        return INTERFACE_VERSION;
    }

    GetFocus() {
        if (Main.sessionMode.isLocked)
            return NO_FOCUS;
        if (Main.overview.visible)
            return SYSTEM_FOCUS;

        const win = global.display.focus_window;
        if (!win || IGNORED_WINDOW_TYPES.has(win.get_window_type()))
            return NO_FOCUS;

        const root = rootWindow(win);
        const [appId, appName] = appIdentity(root);
        const pid = Math.max(root.get_pid(), 0);
        return [appId, appName, pid, win.get_title() ?? ''];
    }
}

export default class PcWellbeingExtension extends Extension {
    enable() {
        this._exported = Gio.DBusExportedObject.wrapJSObject(INTERFACE_XML, new FocusService());
        this._exported.export(Gio.DBus.session, OBJECT_PATH);
        this._ownerId = Gio.bus_own_name_on_connection(
            Gio.DBus.session, BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);
    }

    disable() {
        if (this._ownerId) {
            Gio.bus_unown_name(this._ownerId);
            this._ownerId = 0;
        }
        this._exported?.unexport();
        this._exported = null;
    }
}
