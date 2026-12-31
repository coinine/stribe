import { useEffect, useState } from 'react';
import QRCode from 'qrcode';
import { Copy, Download, ExternalLink } from 'lucide-react';
import { ModalDialog } from './ModalDialog';
import { copyToClipboard } from '../lib/format';
import { useI18n } from '../lib/i18n';
import { useToast } from './Toast';

interface QrCodeSvgProps {
  value: string;
  size?: number;
  className?: string;
}

/** Local client-side vector SVG QR code (zero external CDN requests). */
export function QrCodeSvg({ value, size = 180, className = '' }: QrCodeSvgProps) {
  const [svg, setSvg] = useState<string>('');

  useEffect(() => {
    let active = true;
    QRCode.toString(value, {
      type: 'svg',
      margin: 1,
      errorCorrectionLevel: 'M',
      color: { dark: '#0b1c26', light: '#ffffff' },
    })
      .then((out) => {
        if (active) setSvg(out);
      })
      .catch(() => {
        if (active) setSvg('');
      });
    return () => {
      active = false;
    };
  }, [value]);

  if (!svg) {
    return (
      <div
        style={{ width: size, height: size }}
        className={`rounded-lg bg-white border border-[var(--st-border)] animate-pulse ${className}`}
      />
    );
  }

  return (
    <div
      style={{ width: size, height: size }}
      className={`rounded-lg bg-white p-2 border border-[var(--st-border)] shrink-0 [&>svg]:w-full [&>svg]:h-full ${className}`}
      aria-label={value}
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}

export function QrCodeModal({
  open,
  onClose,
  title,
  url,
  subtitle,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  url: string;
  subtitle?: string;
}) {
  const { t } = useI18n();
  const { showToast } = useToast();

  const handleCopy = async () => {
    const ok = await copyToClipboard(url);
    showToast(ok ? t('common.copied') : t('common.copyFailed'), ok ? 'success' : 'error');
  };

  const handleDownloadSvg = async () => {
    const svg = await QRCode.toString(url, {
      type: 'svg',
      margin: 2,
      errorCorrectionLevel: 'M',
      color: { dark: '#0b1c26', light: '#ffffff' },
    });
    const blob = new Blob([svg], { type: 'image/svg+xml;charset=utf-8' });
    const dlUrl = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = dlUrl;
    a.download = `stribe-qr-${Date.now()}.svg`;
    a.click();
    URL.revokeObjectURL(dlUrl);
  };

  return (
    <ModalDialog open={open} onClose={onClose} title={title} description={subtitle} maxWidth="24rem">
      <div className="flex flex-col items-center gap-4">
        <QrCodeSvg value={url} size={216} />
        <div className="w-full rounded-lg border border-[var(--st-border)] bg-[var(--st-subtle)] px-3 py-2 font-mono text-xs break-all text-[var(--st-ink-secondary)]">
          {url}
        </div>
        <div className="flex flex-wrap items-center justify-center gap-2 w-full">
          <button type="button" onClick={handleCopy} className="st-btn-primary flex-1">
            <Copy className="w-3.5 h-3.5" />
            {t('common.copy')}
          </button>
          <button type="button" onClick={handleDownloadSvg} className="st-btn-secondary">
            <Download className="w-3.5 h-3.5" />
            SVG
          </button>
          <a
            href={url}
            target="_blank"
            rel="noopener noreferrer"
            className="st-btn-secondary"
          >
            <ExternalLink className="w-3.5 h-3.5" />
            {t('common.open')}
          </a>
        </div>
      </div>
    </ModalDialog>
  );
}
