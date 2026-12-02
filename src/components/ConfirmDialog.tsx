// A small yes/no question over the window.
import { useEffect } from "react";

export type ConfirmRequest = { title: string; body: string; action: string; danger?: boolean; onYes: () => void };

type Props = { request: ConfirmRequest; cancel: string; onClose: () => void };

export function ConfirmDialog({ request, cancel, onClose }: Props) {
  useEffect(() => {
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [onClose]);

  return (
    <div className="scrim" onPointerDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog" role="alertdialog" aria-labelledby="dialog-title" aria-describedby="dialog-body">
        <h3 id="dialog-title">{request.title}</h3>
        <p id="dialog-body">{request.body}</p>
        <div className="dialog__actions">
          <button className="btn btn--ghost" onClick={onClose}>
            {cancel}
          </button>
          <button
            autoFocus
            className={`btn ${request.danger ? "btn--danger" : "btn--accent"}`}
            onClick={() => {
              onClose();
              request.onYes();
            }}
          >
            {request.action}
          </button>
        </div>
      </div>
    </div>
  );
}
