import React, { useEffect, useId, useRef } from 'react';
import { X } from 'lucide-react';
import { useI18n } from '../lib/i18n';

interface ModalDialogProps {
  open: boolean;
  onClose: () => void;
  title: string;
  description?: string;
  maxWidth?: string;
  closedBy?: 'any' | 'closerequest' | 'none';
  children: React.ReactNode;
}

/**
 * Reusable native `<dialog>` modal following modern-web-guidance `dialog`:
 * - Opened exclusively via `showModal()` (top layer, inert page, focus containment, Esc handling)
 * - No redundant `role="dialog"` or `aria-modal`
 * - Level-1 heading `<h1>` inside modal scope referenced by `aria-labelledby`
 * - Resets `dialog.returnValue = ''` on close so stale values never leak
 * - Uses `closedby="any"` with pointerdown/pointerup bounding-box fallback for Safari
 */
export function ModalDialog({
  open,
  onClose,
  title,
  description,
  maxWidth = '34rem',
  closedBy = 'any',
  children,
}: ModalDialogProps) {
  const { t } = useI18n();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const descId = useId();
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    const handleClose = () => {
      dialog.returnValue = '';
      onCloseRef.current();
    };

    const handleCancel = (e: Event) => {
      if (closedBy === 'none') {
        e.preventDefault();
      }
    };

    dialog.addEventListener('close', handleClose);
    dialog.addEventListener('cancel', handleCancel);

    // Light-dismiss fallback for browsers (Safari) that lack native `closedBy`
    let removeFallback: (() => void) | undefined;
    if (closedBy === 'any' && !('closedBy' in HTMLDialogElement.prototype)) {
      const isOutside = (e: PointerEvent) => {
        const r = dialog.getBoundingClientRect();
        return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
      };
      let pressedOutside = false;
      const onPointerDown = (e: PointerEvent) => {
        pressedOutside = isOutside(e);
      };
      const onPointerUp = (e: PointerEvent) => {
        if (pressedOutside && isOutside(e)) {
          dialog.close();
        }
        pressedOutside = false;
      };
      dialog.addEventListener('pointerdown', onPointerDown);
      dialog.addEventListener('pointerup', onPointerUp);
      removeFallback = () => {
        dialog.removeEventListener('pointerdown', onPointerDown);
        dialog.removeEventListener('pointerup', onPointerUp);
      };
    }

    return () => {
      dialog.removeEventListener('close', handleClose);
      dialog.removeEventListener('cancel', handleCancel);
      removeFallback?.();
    };
  }, [closedBy]);

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      aria-describedby={description ? descId : undefined}
      {...({ closedby: closedBy } as Record<string, string>)}
      className="st-dialog"
      style={{ '--dialog-max-w': maxWidth } as React.CSSProperties}
    >
      <div className="flex items-start justify-between gap-4 px-5 py-4 border-b border-[var(--st-border)]">
        <div className="min-w-0">
          <h1 id={titleId} className="text-base font-semibold tracking-tight text-[var(--st-ink)]">
            {title}
          </h1>
          {description && (
            <p id={descId} className="mt-1 text-xs text-[var(--st-ink-secondary)]">
              {description}
            </p>
          )}
        </div>
        <button
          type="button"
          onClick={() => dialogRef.current?.close()}
          aria-label={t('common.close')}
          className="st-btn-ghost p-1.5 -mr-1.5 -mt-1 shrink-0"
        >
          <X className="w-4 h-4" />
        </button>
      </div>
      <div className="px-5 py-4 overflow-y-auto">{children}</div>
    </dialog>
  );
}
