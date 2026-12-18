import { AlertTriangle, CheckCircle2, Info, XCircle } from "lucide-react";
import type { ToastItem } from "../types";

interface ToastStackProps {
  toasts: ToastItem[];
  onDismiss: (id: string) => void;
}

export function ToastStack({ toasts, onDismiss }: ToastStackProps) {
  if (toasts.length === 0) return null;

  return (
    <div className="toast-stack">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          className={`toast ${toast.kind}`}
          onClick={() => onDismiss(toast.id)}
          style={{ cursor: "pointer" }}
        >
          {toast.kind === "success" ? (
            <CheckCircle2 size={17} style={{ color: "var(--emerald)", flexShrink: 0, marginTop: 1 }} />
          ) : toast.kind === "warning" ? (
            <AlertTriangle size={17} style={{ color: "var(--amber)", flexShrink: 0, marginTop: 1 }} />
          ) : toast.kind === "error" ? (
            <XCircle size={17} style={{ color: "var(--red)", flexShrink: 0, marginTop: 1 }} />
          ) : (
            <Info size={17} style={{ color: "var(--primary)", flexShrink: 0, marginTop: 1 }} />
          )}
          <div>
            <div className="toast-title">{toast.title}</div>
            {toast.detail && <div className="toast-detail">{toast.detail}</div>}
          </div>
        </div>
      ))}
    </div>
  );
}
