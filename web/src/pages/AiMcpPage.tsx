import { useMemo, useState } from 'react';
import { Copy, ExternalLink, FileText, Play, RefreshCw } from 'lucide-react';
import { useToast } from '../components/Toast';
import { api } from '../lib/api';
import { copyToClipboard, getPublicOrigin } from '../lib/format';
import { useI18n } from '../lib/i18n';
import type { McpToolDefinition } from '../types/api';

type ClientKind = 'cursor' | 'claude' | 'codex' | 't3';

export function AiMcpPage({ publicUrl }: { publicUrl?: string }) {
  const { t, formatApiError } = useI18n();
  const { showToast } = useToast();

  const origin = getPublicOrigin(publicUrl);
  const mcpUrl = `${origin}/mcp`;
  const openApiUrl = `${origin}/api/v1/openapi.json`;
  const llmsUrl = `${origin}/llms.txt`;

  const [clientTab, setClientTab] = useState<ClientKind>('cursor');
  const [tools, setTools] = useState<McpToolDefinition[]>([]);
  const [selectedTool, setSelectedTool] = useState<string>('get_platform_overview');
  const [argsJson, setArgsJson] = useState<string>('{}');
  const [loadingTools, setLoadingTools] = useState(false);
  const [runningTool, setRunningTool] = useState(false);
  const [rpcOutput, setRpcOutput] = useState<string>('');
  const [rpcError, setRpcError] = useState<string | null>(null);

  const [llmsText, setLlmsText] = useState<string>('');
  const [loadingLlms, setLoadingLlms] = useState(false);

  const configs = useMemo<Record<ClientKind, string>>(
    () => ({
      cursor: JSON.stringify(
        {
          mcpServers: {
            stribe: {
              url: mcpUrl,
              headers: {
                Authorization: 'Bearer stb_your_mcp_token',
              },
            },
          },
        },
        null,
        2,
      ),
      claude: JSON.stringify(
        {
          mcpServers: {
            stribe: {
              command: 'npx',
              args: [
                '-y',
                'mcp-remote',
                mcpUrl,
                '--header',
                'Authorization: Bearer stb_your_mcp_token',
              ],
            },
          },
        },
        null,
        2,
      ),
      codex: `[mcp_servers.stribe]\nurl = "${mcpUrl}"\nbearer_token_env_var = "STRIBE_MCP_TOKEN"`,
      t3: JSON.stringify(
        {
          name: 'stribe',
          transport: 'streamable-http',
          url: mcpUrl,
          headers: {
            Authorization: 'Bearer stb_your_mcp_token',
          },
        },
        null,
        2,
      ),
    }),
    [mcpUrl],
  );

  const copyText = async (text: string) => {
    const ok = await copyToClipboard(text);
    showToast(ok ? t('common.copied') : t('common.copyFailed'), ok ? 'success' : 'error');
  };

  const handleFetchTools = async () => {
    setLoadingTools(true);
    setRpcError(null);
    try {
      const res = await api.mcpRpc<{ tools?: McpToolDefinition[] }>('tools/list', {});
      if (res.error) {
        setRpcError(`${res.error.code}: ${res.error.message}`);
      } else {
        const list = res.result?.tools ?? [];
        setTools(list);
        if (list.length > 0 && !list.some((item) => item.name === selectedTool)) {
          setSelectedTool(list[0].name);
        }
      }
      setRpcOutput(JSON.stringify(res, null, 2));
    } catch (err) {
      setRpcError(formatApiError(err));
    } finally {
      setLoadingTools(false);
    }
  };

  const handleRunTool = async () => {
    setRpcError(null);
    let parsedArgs: Record<string, unknown> = {};
    try {
      const raw = argsJson.trim() ? JSON.parse(argsJson) : {};
      if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
        setRpcError(t('ai.invalidJson'));
        return;
      }
      parsedArgs = raw as Record<string, unknown>;
    } catch {
      setRpcError(t('ai.invalidJson'));
      return;
    }

    setRunningTool(true);
    try {
      const res = await api.mcpRpc('tools/call', {
        name: selectedTool,
        arguments: parsedArgs,
      });
      if (res.error) {
        setRpcError(`${res.error.code}: ${res.error.message}`);
      }
      setRpcOutput(JSON.stringify(res, null, 2));
    } catch (err) {
      setRpcError(formatApiError(err));
    } finally {
      setRunningTool(false);
    }
  };

  const handleLoadLlms = async () => {
    setLoadingLlms(true);
    try {
      const txt = await api.fetchLlmsTxt();
      setLlmsText(txt);
    } catch (err) {
      showToast(formatApiError(err), 'error');
    } finally {
      setLoadingLlms(false);
    }
  };

  const activeToolDef = tools.find((item) => item.name === selectedTool);

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-xl font-semibold tracking-tight text-[var(--st-ink)]">{t('ai.title')}</h1>
        <p className="mt-1 text-sm text-[var(--st-ink-secondary)] max-w-3xl">{t('ai.subtitle')}</p>
      </div>

      {/* Live Endpoints Bar */}
      <section className="st-surface rounded-xl divide-y divide-[var(--st-border)]">
        <div className="px-5 py-3.5">
          <h2 className="text-sm font-semibold text-[var(--st-ink)]">{t('ai.endpointTitle')}</h2>
        </div>
        {[
          { label: t('ai.mcpEndpoint'), value: mcpUrl, external: false },
          { label: t('ai.openApiSpec'), value: openApiUrl, external: true },
          { label: t('ai.llmsTxt'), value: llmsUrl, external: true },
        ].map((row) => (
          <div
            key={row.label}
            className="px-5 py-3 flex flex-col sm:flex-row sm:items-center justify-between gap-2"
          >
            <div className="min-w-0">
              <div className="text-xs font-medium text-[var(--st-ink-secondary)]">{row.label}</div>
              <div className="mt-0.5 font-mono text-xs text-[var(--st-ink)] break-all">{row.value}</div>
            </div>
            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={() => copyText(row.value)}
                className="st-btn-secondary py-1 px-2.5 text-xs"
              >
                <Copy className="w-3.5 h-3.5" />
                {t('common.copy')}
              </button>
              {row.external && (
                <a
                  href={row.value}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="st-btn-secondary py-1 px-2.5 text-xs"
                >
                  <ExternalLink className="w-3.5 h-3.5" />
                  {t('common.open')}
                </a>
              )}
            </div>
          </div>
        ))}
      </section>

      {/* Client Config Snippets */}
      <section className="st-surface rounded-xl p-5 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-base font-semibold text-[var(--st-ink)]">{t('ai.configsTitle')}</h2>
            <p className="mt-0.5 text-xs text-[var(--st-ink-secondary)]">{t('ai.configsDesc')}</p>
          </div>
          <div className="flex items-center gap-1.5">
            <div className="inline-flex rounded-lg border border-[var(--st-border)] bg-[var(--st-sidebar)] p-0.5">
              {(
                [
                  ['cursor', 'Cursor'],
                  ['claude', 'Claude Desktop'],
                  ['codex', 'Codex'],
                  ['t3', 'T3 Code'],
                ] as [ClientKind, string][]
              ).map(([key, label]) => (
                <button
                  key={key}
                  type="button"
                  onClick={() => setClientTab(key)}
                  className={`px-2.5 py-1 rounded-md text-xs font-medium cursor-pointer ${
                    clientTab === key
                      ? 'bg-[var(--st-surface)] text-[var(--st-ink)]'
                      : 'text-[var(--st-ink-secondary)]'
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
            <button
              type="button"
              onClick={() => copyText(configs[clientTab])}
              className="st-btn-secondary py-1.5 text-xs"
            >
              <Copy className="w-3.5 h-3.5" />
              {t('common.copy')}
            </button>
          </div>
        </div>
        <pre className="rounded-lg border border-[var(--st-border)] bg-[var(--st-sidebar)] p-4 overflow-x-auto font-mono text-xs leading-relaxed text-[var(--st-ink)]">
          <code>{configs[clientTab]}</code>
        </pre>
      </section>

      {/* Interactive MCP Tool Tester */}
      <section className="st-surface rounded-xl p-5 space-y-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2 className="text-base font-semibold text-[var(--st-ink)]">{t('ai.testerTitle')}</h2>
            <p className="mt-0.5 text-xs text-[var(--st-ink-secondary)]">{t('ai.testerDesc')}</p>
          </div>
          <button
            type="button"
            onClick={handleFetchTools}
            disabled={loadingTools}
            className="st-btn-secondary"
          >
            <RefreshCw className={`w-4 h-4 ${loadingTools ? 'animate-spin' : ''}`} />
            {loadingTools ? t('ai.fetchingTools') : t('ai.fetchTools')}
          </button>
        </div>

        <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
          <div className="lg:col-span-5 space-y-3">
            <div>
              <label className="block text-xs font-medium text-[var(--st-ink-secondary)] mb-1">
                {t('ai.selectTool')}
              </label>
              <select
                value={selectedTool}
                onChange={(e) => {
                  setSelectedTool(e.target.value);
                  setArgsJson('{}');
                }}
                className="st-select font-mono text-xs"
              >
                {tools.length > 0 ? (
                  tools.map((tool) => (
                    <option key={tool.name} value={tool.name}>
                      {tool.name}
                    </option>
                  ))
                ) : (
                  <>
                    <option value="get_platform_overview">get_platform_overview</option>
                    <option value="list_apps">list_apps</option>
                    <option value="get_app">get_app</option>
                    <option value="list_releases">list_releases</option>
                    <option value="get_install_links">get_install_links</option>
                    <option value="list_short_links">list_short_links</option>
                  </>
                )}
              </select>
              {activeToolDef?.description && (
                <p className="mt-1.5 text-xs text-[var(--st-ink-secondary)] leading-relaxed">
                  {activeToolDef.description}
                </p>
              )}
            </div>

            <div>
              <label className="block text-xs font-medium text-[var(--st-ink-secondary)] mb-1">
                {t('ai.argsJson')}
              </label>
              <textarea
                rows={5}
                value={argsJson}
                onChange={(e) => setArgsJson(e.target.value)}
                spellCheck={false}
                className="st-textarea font-mono text-xs"
              />
            </div>

            {rpcError && (
              <div className="rounded-lg border border-red-600/25 bg-[var(--st-danger-soft)] px-3 py-2 text-xs text-[var(--st-danger)]">
                {rpcError}
              </div>
            )}

            <button
              type="button"
              onClick={handleRunTool}
              disabled={runningTool}
              className="st-btn-primary w-full"
            >
              <Play className="w-4 h-4" />
              {runningTool ? t('ai.runningTool') : t('ai.runTool')}
            </button>
          </div>

          <div className="lg:col-span-7 flex flex-col">
            <div className="flex items-center justify-between mb-1">
              <span className="text-xs font-medium text-[var(--st-ink-secondary)]">
                {t('ai.responseLabel')}
              </span>
              {rpcOutput && (
                <button
                  type="button"
                  onClick={() => copyText(rpcOutput)}
                  className="st-btn-ghost px-2 py-0.5 text-xs"
                >
                  <Copy className="w-3 h-3" />
                  {t('common.copy')}
                </button>
              )}
            </div>
            <pre className="flex-1 min-h-56 max-h-96 rounded-lg border border-[var(--st-border)] bg-[var(--st-sidebar)] p-3.5 overflow-auto font-mono text-xs leading-relaxed text-[var(--st-ink)]">
              <code>{rpcOutput || '// Click "Load tools/list" or "Run tools/call"'}</code>
            </pre>
          </div>
        </div>
      </section>

      {/* /llms.txt Preview */}
      <section className="st-surface rounded-xl p-5 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-base font-semibold text-[var(--st-ink)]">{t('ai.llmsPreviewTitle')}</h2>
          <button
            type="button"
            onClick={handleLoadLlms}
            disabled={loadingLlms}
            className="st-btn-secondary py-1.5 text-xs"
          >
            <FileText className="w-3.5 h-3.5" />
            {loadingLlms ? t('common.loading') : t('ai.loadLlms')}
          </button>
        </div>
        {llmsText && (
          <pre className="rounded-lg border border-[var(--st-border)] bg-[var(--st-sidebar)] p-4 max-h-80 overflow-auto font-mono text-xs leading-relaxed whitespace-pre-wrap text-[var(--st-ink)]">
            {llmsText}
          </pre>
        )}
      </section>
    </div>
  );
}
