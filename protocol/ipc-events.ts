/**
 * Contrat IPC temps réel entre `core/` (moteur OS + MCP) et `app/` (Tauri UI + Curseur Overlay).
 */

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type PermissionScope =
  | "read_ui_tree"
  | "mouse_keyboard"
  | "launch_app"
  | "manage_desktop"
  | "filesystem";

export type CoreToAppEvent =
  | {
      type: "cursor_move";
      x: number;
      y: number;
      target_bounds?: Rect;
      label?: string;
    }
  | {
      type: "cursor_click";
      x: number;
      y: number;
      button: "left" | "right" | "middle";
      double_click: boolean;
    }
  | {
      type: "keyboard_activity";
      summary: string;
    }
  | {
      type: "permission_request";
      request_id: string;
      scope: PermissionScope;
      description: string;
      tool_name: string;
    }
  | {
      type: "action_log";
      timestamp_ms: number;
      tool: string;
      summary: string;
      estimated_tokens: number;
      estimated_tokens_saved: number;
    };

export type AppToCoreCommand =
  | {
      type: "permission_response";
      request_id: string;
      granted: boolean;
      remember_for_session: boolean;
    }
  | {
      type: "emergency_stop";
      reason?: string;
    }
  | {
      type: "set_paused";
      paused: boolean;
    };
