/**
 * Modern Web Guidance (`validate-input-after-interaction`) ARIA & fallback controller.
 * - Initializes form fields with `aria-invalid="false"` so Firefox/Safari don't expose empty
 *   required fields as invalid before interaction.
 * - Links each field's `data-error` ID into `aria-describedby` ONLY while invalid.
 * - Uses one polite live region to announce validation errors after blur/change.
 * - Provides `.user-invalid-fallback` for browsers lacking `:user-invalid`.
 */

let initialized = false;

function linkError(el: HTMLElement, shown: boolean): void {
  const errorId = el.dataset.error;
  if (!errorId) return;
  const ids = (el.getAttribute('aria-describedby') || '')
    .split(/\s+/)
    .filter((id) => id && id !== errorId);
  if (shown) ids.push(errorId);
  if (ids.length) {
    el.setAttribute('aria-describedby', ids.join(' '));
  } else {
    el.removeAttribute('aria-describedby');
  }
}

function spokenText(node: HTMLElement): string {
  const copy = node.cloneNode(true) as HTMLElement;
  copy.querySelectorAll('[aria-hidden="true"]').forEach((n) => n.remove());
  copy.querySelectorAll('[role="img"][aria-label]').forEach((n) => {
    n.replaceWith(`${n.getAttribute('aria-label')}: `);
  });
  return (copy.textContent || '').replace(/\s+/g, ' ').trim();
}

export function initFormValidationSync(): void {
  if (initialized || typeof document === 'undefined') return;
  initialized = true;

  const supportsUserInvalid =
    typeof CSS !== 'undefined' && typeof CSS.supports === 'function'
      ? CSS.supports('selector(:user-invalid)')
      : false;

  const announcer = document.createElement('div');
  announcer.setAttribute('aria-live', 'polite');
  announcer.className = 'visually-hidden';
  document.body.append(announcer);

  let announceTimer: number | undefined;
  let announcedField: HTMLElement | null = null;
  const flagged = new WeakSet<Element>();
  const announced = new WeakSet<Element>();
  const dirtyState = new WeakMap<Element, { hasInteracted: boolean; hasBlurred: boolean }>();

  const announceError = (el: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement) => {
    const errorId = el.dataset.error;
    if (!errorId) return;
    const errorEl = document.getElementById(errorId);
    if (!errorEl) return;
    const label = el.labels?.[0] ? `${spokenText(el.labels[0])}: ` : '';
    window.clearTimeout(announceTimer);
    announcer.textContent = '';
    announcedField = el;
    announceTimer = window.setTimeout(() => {
      announcer.textContent = label + spokenText(errorEl);
    }, 500);
  };

  const syncAria = (target: EventTarget | null, announce = false) => {
    if (!(target instanceof HTMLElement)) return;
    if (!target.matches('input, select, textarea')) return;
    const el = target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;

    const invalid = supportsUserInvalid
      ? el.matches(':user-invalid')
      : el.classList.contains('user-invalid-fallback');

    if (invalid) {
      if (announce && !announced.has(el)) {
        announceError(el);
        announced.add(el);
      }
      el.setAttribute('aria-invalid', 'true');
      linkError(el, true);
      flagged.add(el);
    } else if (flagged.has(el) || el.getAttribute('aria-invalid') !== 'true') {
      el.setAttribute('aria-invalid', 'false');
      linkError(el, false);
      flagged.delete(el);
      announced.delete(el);
      if (announcedField === el) {
        window.clearTimeout(announceTimer);
        announcer.textContent = '';
      }
    }
  };

  const updateFallbackState = (el: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement) => {
    const isValid = el.validity.valid;
    el.classList.toggle('user-invalid-fallback', !isValid);
    el.classList.toggle('user-valid-fallback', isValid);
  };

  const seedInitial = (root: ParentNode) => {
    root.querySelectorAll('input, select, textarea').forEach((el) => {
      if (!el.hasAttribute('aria-invalid')) {
        el.setAttribute('aria-invalid', 'false');
      }
    });
  };

  seedInitial(document);

  const observer = new MutationObserver((records) => {
    for (const rec of records) {
      for (const node of rec.addedNodes) {
        if (node instanceof HTMLElement) {
          if (node.matches('input, select, textarea')) {
            if (!node.hasAttribute('aria-invalid')) node.setAttribute('aria-invalid', 'false');
          } else {
            seedInitial(node);
          }
        }
      }
    }
  });
  observer.observe(document.body, { childList: true, subtree: true });

  document.addEventListener(
    'blur',
    (e) => {
      const target = e.target;
      if (!supportsUserInvalid && target instanceof HTMLElement && target.matches('input, select, textarea')) {
        const el = target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;
        const st = dirtyState.get(el) || { hasInteracted: false, hasBlurred: false };
        st.hasBlurred = true;
        dirtyState.set(el, st);
        if (st.hasInteracted) updateFallbackState(el);
      }
      syncAria(target, true);
    },
    true,
  );

  document.addEventListener('input', (e) => {
    const target = e.target;
    if (!supportsUserInvalid && target instanceof HTMLElement && target.matches('input, select, textarea')) {
      const el = target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;
      const st = dirtyState.get(el) || { hasInteracted: false, hasBlurred: false };
      st.hasInteracted = true;
      dirtyState.set(el, st);
      if (st.hasBlurred) updateFallbackState(el);
    }
    if (target instanceof HTMLElement && target.hasAttribute('aria-invalid')) {
      syncAria(target);
    }
  });

  document.addEventListener(
    'change',
    (e) => {
      const target = e.target;
      if (!supportsUserInvalid && target instanceof HTMLElement && target.matches('input, select, textarea')) {
        const el = target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;
        const st = dirtyState.get(el) || { hasInteracted: false, hasBlurred: false };
        st.hasInteracted = true;
        dirtyState.set(el, st);
        if (st.hasBlurred) updateFallbackState(el);
      }
      syncAria(target, true);
    },
    true,
  );

  document.addEventListener(
    'invalid',
    (e) => {
      const target = e.target;
      if (target instanceof HTMLElement && target.matches('input, select, textarea')) {
        const el = target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;
        if (!supportsUserInvalid) {
          dirtyState.set(el, { hasInteracted: true, hasBlurred: true });
          updateFallbackState(el);
        }
        announced.add(el);
        syncAria(el);
      }
    },
    true,
  );

  document.addEventListener(
    'reset',
    (e) => {
      const form = e.target;
      if (!(form instanceof HTMLFormElement)) return;
      window.setTimeout(() => {
        Array.from(form.elements).forEach((el) => {
          if (el instanceof HTMLElement && el.matches('input, select, textarea')) {
            dirtyState.delete(el);
            el.classList.remove('user-invalid-fallback', 'user-valid-fallback');
            syncAria(el);
          }
        });
      });
    },
    true,
  );
}
