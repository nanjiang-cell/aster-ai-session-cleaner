import { useLocation, useNavigate } from 'react-router-dom';
import { useEffect, useMemo } from 'react';

import { AppShell } from '@/components/layout/app-shell';
import { DetailEmpty, DetailPanel } from '@/components/common/detail-panel';
import { useDataServices } from '@/app/providers/data-provider';
import { listenMonitoringTick } from '@/services/tauri';
import { useDataRevision } from '@/stores/data-revision';
import { useUiStore } from '@/stores/ui-store';
import { useSessionStore } from '@/stores/session-store';
import { DashboardPage } from '@/features/dashboard/DashboardPage';
import { AgentsPage } from '@/features/agents/AgentsPage';
import { WorkspaceDetailPanel, WorkspacesPage } from '@/features/workspaces/WorkspacesPage';
import { ArtifactDetailPanel, ArtifactsPage } from '@/features/artifacts/ArtifactsPage';
import { RelationDetailPanel, RelationsPage } from '@/features/relations/RelationsPage';
import { StorageAnalysisPage } from '@/features/storage-analysis/StorageAnalysisPage';
import { QuarantinePage } from '@/features/quarantine/QuarantinePage';
import { ProtectionDetailPanel, ProtectionPage } from '@/features/protection/ProtectionPage';
import { SettingsPage } from '@/features/settings/SettingsPage';

type PageKey =
  | 'dashboard'
  | 'agents'
  | 'workspaces'
  | 'artifacts'
  | 'relations'
  | 'storage-analysis'
  | 'quarantine'
  | 'protection'
  | 'settings';

const PAGE_BY_PATH: Record<string, PageKey> = {
  '/dashboard': 'dashboard',
  '/agents': 'agents',
  '/workspaces': 'workspaces',
  '/artifacts': 'artifacts',
  '/relations': 'relations',
  '/storage-analysis': 'storage-analysis',
  '/quarantine': 'quarantine',
  '/protection': 'protection',
  '/settings': 'settings',
};

/**
 * Renders the active page together with its detail panel. The route decides
 * which page and which detail panel are shown.
 */
export function App() {
  const location = useLocation();
  const navigate = useNavigate();
  const selectedId = useUiStore((state) => state.selectedId);
  const select = useUiStore((state) => state.select);
  const selectedSessionId = useSessionStore((state) => state.selectedSessionId);
  const services = useDataServices();
  const bump = useDataRevision((state) => state.bump);

  const pageKey: PageKey = PAGE_BY_PATH[location.pathname] ?? 'dashboard';

  // Background monitoring: the Rust loop refreshes its snapshot cache and emits
  // `monitoring://tick`; pull the fresh snapshot and reload every list.
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listenMonitoringTick(() => {
      void services
        .sync()
        .then(() => bump())
        .catch(() => undefined);
    })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [services, bump]);

  // Deep links: /agents?selected=<id>, /workspaces?selected=<id>, ….
  // The agents route owns its own selection state (agent + session) and syncs
  // the URL params inside AgentsPage, so it is skipped here.
  useEffect(() => {
    if (pageKey === 'agents') return;
    const params = new URLSearchParams(location.search);
    const selected = params.get('selected');
    if (selected) select(selected);
  }, [location.search, pageKey, select]);

  // Switching pages clears the previous page's selection (non-agent pages).
  useEffect(() => {
    if (pageKey !== 'agents' && !location.search) select(null);
  }, [location.pathname, location.search, pageKey, select]);

  useEffect(() => {
    if (!PAGE_BY_PATH[location.pathname]) {
      navigate('/dashboard', { replace: true });
    }
  }, [location.pathname, navigate]);

  const detail = useMemo(() => {
    switch (pageKey) {
      case 'agents':
        // Agent management page never uses the right-hand detail drawer:
        // selection stays in the page, details open in centered modals.
        return null;
      case 'workspaces':
        return (
          <DetailPanel title="工作空间详情" subtitle={selectedId ? undefined : '未选择'}>
            <WorkspaceDetailPanel />
          </DetailPanel>
        );
      case 'artifacts':
        return (
          <DetailPanel title="AI 产物详情" subtitle={selectedId ? undefined : '未选择'}>
            <ArtifactDetailPanel />
          </DetailPanel>
        );
      case 'relations':
        return (
          <DetailPanel title="关联详情" subtitle={selectedId ? undefined : '未选择'}>
            <RelationDetailPanel />
          </DetailPanel>
        );
      case 'protection':
        return (
          <DetailPanel title="规则详情" subtitle={selectedId ? undefined : '未选择'}>
            <ProtectionDetailPanel />
          </DetailPanel>
        );
      default:
        return (
          <DetailPanel title="详情">
            <DetailEmpty />
          </DetailPanel>
        );
    }
  }, [pageKey, selectedId, selectedSessionId]);

  const page = useMemo(() => {
    switch (pageKey) {
      case 'dashboard':
        return <DashboardPage />;
      case 'agents':
        return <AgentsPage />;
      case 'workspaces':
        return <WorkspacesPage />;
      case 'artifacts':
        return <ArtifactsPage />;
      case 'relations':
        return <RelationsPage />;
      case 'storage-analysis':
        return <StorageAnalysisPage />;
      case 'quarantine':
        return <QuarantinePage />;
      case 'protection':
        return <ProtectionPage />;
      case 'settings':
        return <SettingsPage />;
      default:
        return <DashboardPage />;
    }
  }, [pageKey]);

  return <AppShell detail={detail}>{page}</AppShell>;
}
