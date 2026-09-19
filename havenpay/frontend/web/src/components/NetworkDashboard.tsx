// Copyright (c) 2026 HavenPay Technologies Limited

import React, { useState, useEffect } from 'react';
import {
  Activity,
  Server,
  Database,
  Zap,
  RefreshCw,
  Copy,
  Check,
  TrendingUp,
  AlertCircle,
  FileCode2,
  Clock,
  Radio,
} from 'lucide-react';
import {
  NetworkStatusResponse,
  fetchNetworkStatus,
  fetchPrometheusMetrics,
} from '../services/api';

export const NetworkDashboard: React.FC = () => {
  const [statusData, setStatusData] = useState<NetworkStatusResponse | null>(null);
  const [metricsText, setMetricsText] = useState<string>('');
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);
  const [autoRefresh, setAutoRefresh] = useState<boolean>(true);
  const [lastRefreshed, setLastRefreshed] = useState<Date>(new Date());
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [activeSubTab, setActiveSubTab] = useState<'telemetry' | 'prometheus' | 'topology'>('telemetry');
  const [metricsFilter, setMetricsFilter] = useState<string>('');

  const loadData = async () => {
    try {
      setLoading(true);
      setError(null);
      const [status, rawMetrics] = await Promise.all([
        fetchNetworkStatus(),
        fetchPrometheusMetrics().catch(() => '# Metrics endpoint temporarily unavailable'),
      ]);
      setStatusData(status);
      setMetricsText(rawMetrics);
      setLastRefreshed(new Date());
    } catch (err: any) {
      setError(err?.message || 'Failed to load network telemetry');
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadData();
  }, []);

  useEffect(() => {
    if (!autoRefresh) return;
    const interval = setInterval(() => {
      loadData();
    }, 5000);
    return () => clearInterval(interval);
  }, [autoRefresh]);

  const copyToClipboard = (text: string, key: string) => {
    navigator.clipboard.writeText(text);
    setCopiedKey(key);
    setTimeout(() => setCopiedKey(null), 2000);
  };

  const isHealthy =
    statusData?.lightning_network.status === 'connected' &&
    statusData?.database.status === 'connected';

  const filteredMetrics = metricsText
    .split('\n')
    .filter((line) => !metricsFilter || line.toLowerCase().includes(metricsFilter.toLowerCase()))
    .join('\n');

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '24px' }}>
      {/* Header Banner */}
      <div className="glass-panel" style={{ padding: '24px', borderRadius: '16px' }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '16px' }}>
          <div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '12px', marginBottom: '6px' }}>
              <div
                style={{
                  background: 'linear-gradient(135deg, rgba(6, 182, 212, 0.2), rgba(2, 132, 199, 0.4))',
                  padding: '10px',
                  borderRadius: '12px',
                  border: '1px solid rgba(6, 182, 212, 0.3)',
                }}
              >
                <Activity size={24} color="var(--accent-cyan)" />
              </div>
              <div>
                <h1 style={{ fontSize: '1.5rem', fontWeight: 700, color: '#FFFFFF' }}>
                  Network & Infrastructure Telemetry
                </h1>
                <p style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
                  Real-time telemetry across Lightning nodes, PostgreSQL connection pools, and API traffic
                </p>
              </div>
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
            {/* Global Health Badge */}
            <span className={`badge ${isHealthy ? 'badge-emerald' : 'badge-rose'}`}>
              <span
                style={{
                  width: 8,
                  height: 8,
                  borderRadius: '50%',
                  background: isHealthy ? '#10B981' : '#F43F5E',
                  display: 'inline-block',
                  animation: 'pulse 1.5s infinite',
                }}
              ></span>
              {isHealthy ? 'All Systems Operational' : 'Degraded Services'}
            </span>

            {/* Auto Refresh Toggle */}
            <button
              onClick={() => setAutoRefresh(!autoRefresh)}
              className="btn-secondary"
              style={{
                fontSize: '0.8rem',
                padding: '8px 14px',
                borderColor: autoRefresh ? 'var(--accent-cyan)' : 'var(--border-glass)',
                color: autoRefresh ? 'var(--accent-cyan)' : 'var(--text-muted)',
              }}
            >
              <Radio size={14} />
              {autoRefresh ? 'Live Polling (5s)' : 'Paused'}
            </button>

            {/* Refresh Button */}
            <button
              onClick={loadData}
              disabled={loading}
              className="btn-primary"
              style={{ fontSize: '0.8rem', padding: '8px 14px' }}
            >
              <RefreshCw size={14} className={loading ? 'spin' : ''} />
              Refresh
            </button>
          </div>
        </div>

        {error && (
          <div
            style={{
              marginTop: '16px',
              padding: '12px 16px',
              borderRadius: '8px',
              background: 'rgba(244, 63, 94, 0.15)',
              border: '1px solid rgba(244, 63, 94, 0.3)',
              color: 'var(--accent-rose)',
              display: 'flex',
              alignItems: 'center',
              gap: '8px',
              fontSize: '0.875rem',
            }}
          >
            <AlertCircle size={16} />
            <span>Telemetry Error: {error}</span>
          </div>
        )}
      </div>

      {/* Primary Status Metric Cards */}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))', gap: '20px' }}>
        {/* Card 1: Lightning Node */}
        <div className="glass-panel" style={{ padding: '20px', borderRadius: '14px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '14px' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
              <Zap size={20} color="var(--accent-cyan)" />
              <span style={{ fontWeight: 600, fontSize: '0.95rem' }}>Lightning Node</span>
            </div>
            <span
              className={`badge ${
                statusData?.lightning_network.status === 'connected' ? 'badge-emerald' : 'badge-rose'
              }`}
            >
              {statusData?.lightning_network.status || 'Offline'}
            </span>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: '10px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Adapter Provider:</span>
              <span style={{ fontWeight: 600, textTransform: 'uppercase', color: 'var(--accent-cyan)' }}>
                {statusData?.lightning_network.provider || 'mock'}
              </span>
            </div>

            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Node Alias:</span>
              <span style={{ fontWeight: 600 }}>
                {statusData?.lightning_network.alias || 'HavenPay-Node'}
              </span>
            </div>

            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Round-Trip Ping:</span>
              <span style={{ fontWeight: 600, color: 'var(--accent-emerald)' }}>
                {statusData?.lightning_network.ping_latency_ms != null
                  ? `${statusData.lightning_network.ping_latency_ms} ms`
                  : 'N/A'}
              </span>
            </div>

            {statusData?.lightning_network.node_id && (
              <div style={{ marginTop: '6px', paddingTop: '8px', borderTop: '1px solid var(--border-glass)' }}>
                <span style={{ fontSize: '0.75rem', color: 'var(--text-dim)', display: 'block', marginBottom: '4px' }}>
                  Node Public Key:
                </span>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', background: 'rgba(0,0,0,0.3)', padding: '6px 10px', borderRadius: '6px' }}>
                  <code style={{ fontSize: '0.75rem', color: 'var(--accent-cyan)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: '180px' }}>
                    {statusData.lightning_network.node_id}
                  </code>
                  <button
                    onClick={() => copyToClipboard(statusData.lightning_network.node_id!, 'node_id')}
                    style={{ background: 'none', border: 'none', color: 'var(--text-muted)', cursor: 'pointer' }}
                    title="Copy Node ID"
                  >
                    {copiedKey === 'node_id' ? <Check size={14} color="#10B981" /> : <Copy size={14} />}
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>

        {/* Card 2: Channels & Chain */}
        <div className="glass-panel" style={{ padding: '20px', borderRadius: '14px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '14px' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
              <Server size={20} color="var(--accent-violet)" />
              <span style={{ fontWeight: 600, fontSize: '0.95rem' }}>Channel Topology</span>
            </div>
            <span className="badge badge-violet">Mainnet Synced</span>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: '10px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Active Channels:</span>
              <span style={{ fontWeight: 700, fontSize: '1.1rem', color: '#FFFFFF' }}>
                {statusData?.lightning_network.num_channels ?? 0}
              </span>
            </div>

            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Block Height:</span>
              <span style={{ fontWeight: 700, color: 'var(--accent-cyan)' }}>
                #{statusData?.lightning_network.block_height?.toLocaleString() ?? '850,000'}
              </span>
            </div>

            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>JIT Channel Liquidity:</span>
              <span style={{ fontWeight: 600, color: 'var(--accent-emerald)' }}>Autonomous LSP</span>
            </div>

            <div style={{ marginTop: '6px', paddingTop: '8px', borderTop: '1px solid var(--border-glass)' }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                <span>Fee Policy:</span>
                <span style={{ color: 'var(--accent-cyan)' }}>1% Exact Minor Units</span>
              </div>
            </div>
          </div>
        </div>

        {/* Card 3: PostgreSQL Database */}
        <div className="glass-panel" style={{ padding: '20px', borderRadius: '14px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '14px' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
              <Database size={20} color="var(--accent-emerald)" />
              <span style={{ fontWeight: 600, fontSize: '0.95rem' }}>PostgreSQL Pool</span>
            </div>
            <span
              className={`badge ${
                statusData?.database.status === 'connected' ? 'badge-emerald' : 'badge-rose'
              }`}
            >
              {statusData?.database.status || 'Disconnected'}
            </span>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: '10px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Total Pool Size:</span>
              <span style={{ fontWeight: 600 }}>{statusData?.database.pool_size ?? 0} connections</span>
            </div>

            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Idle Available:</span>
              <span style={{ fontWeight: 600, color: 'var(--accent-emerald)' }}>
                {statusData?.database.pool_idle ?? 0}
              </span>
            </div>

            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Query Ping Latency:</span>
              <span style={{ fontWeight: 600, color: 'var(--accent-emerald)' }}>
                {statusData?.database.ping_latency_ms != null ? `${statusData.database.ping_latency_ms} ms` : 'N/A'}
              </span>
            </div>

            <div style={{ marginTop: '6px', paddingTop: '8px', borderTop: '1px solid var(--border-glass)' }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                <span>Ledger Architecture:</span>
                <span style={{ color: 'var(--accent-emerald)' }}>Strict Append-Only</span>
              </div>
            </div>
          </div>
        </div>

        {/* Card 4: Traffic & Ingress */}
        <div className="glass-panel" style={{ padding: '20px', borderRadius: '14px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '14px' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
              <TrendingUp size={20} color="var(--accent-cyan)" />
              <span style={{ fontWeight: 600, fontSize: '0.95rem' }}>Gateway Traffic</span>
            </div>
            <span className="badge badge-cyan">Axum / Tokio</span>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: '10px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Total Requests:</span>
              <span style={{ fontWeight: 700, fontSize: '1.1rem', color: '#FFFFFF' }}>
                {statusData?.traffic_metrics.total_requests?.toLocaleString() ?? 0}
              </span>
            </div>

            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Success Rate (2xx):</span>
              <span style={{ fontWeight: 600, color: 'var(--accent-emerald)' }}>
                {statusData?.traffic_metrics.total_requests
                  ? `${(
                      (statusData.traffic_metrics.successful_requests /
                        statusData.traffic_metrics.total_requests) *
                      100
                    ).toFixed(1)}%`
                  : '100%'}
              </span>
            </div>

            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.85rem' }}>
              <span style={{ color: 'var(--text-muted)' }}>Latency (p95):</span>
              <span style={{ fontWeight: 600 }}>
                {statusData?.traffic_metrics.latency_p95_ms ?? 0} ms
              </span>
            </div>

            <div style={{ marginTop: '6px', paddingTop: '8px', borderTop: '1px solid var(--border-glass)' }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                <span>Rate Limiting:</span>
                <span style={{ color: 'var(--accent-cyan)' }}>Sliding Window 60/m</span>
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* Sub-Navigation Tabs */}
      <div style={{ display: 'flex', gap: '10px', borderBottom: '1px solid var(--border-glass)', paddingBottom: '12px' }}>
        <button
          onClick={() => setActiveSubTab('telemetry')}
          className={`btn-secondary ${activeSubTab === 'telemetry' ? 'glass-card-accent' : ''}`}
          style={{
            background: activeSubTab === 'telemetry' ? 'rgba(6, 182, 212, 0.15)' : 'transparent',
            color: activeSubTab === 'telemetry' ? 'var(--accent-cyan)' : 'var(--text-muted)',
            border: activeSubTab === 'telemetry' ? '1px solid var(--accent-cyan)' : '1px solid transparent',
          }}
        >
          <Activity size={16} />
          Detailed Health Breakdown
        </button>

        <button
          onClick={() => setActiveSubTab('prometheus')}
          className={`btn-secondary ${activeSubTab === 'prometheus' ? 'glass-card-accent' : ''}`}
          style={{
            background: activeSubTab === 'prometheus' ? 'rgba(139, 92, 246, 0.15)' : 'transparent',
            color: activeSubTab === 'prometheus' ? 'var(--accent-violet)' : 'var(--text-muted)',
            border: activeSubTab === 'prometheus' ? '1px solid var(--accent-violet)' : '1px solid transparent',
          }}
        >
          <FileCode2 size={16} />
          Prometheus Metrics Exporter
        </button>

        <button
          onClick={() => setActiveSubTab('topology')}
          className={`btn-secondary ${activeSubTab === 'topology' ? 'glass-card-accent' : ''}`}
          style={{
            background: activeSubTab === 'topology' ? 'rgba(16, 185, 129, 0.15)' : 'transparent',
            color: activeSubTab === 'topology' ? 'var(--accent-emerald)' : 'var(--text-muted)',
            border: activeSubTab === 'topology' ? '1px solid var(--accent-emerald)' : '1px solid transparent',
          }}
        >
          <Server size={16} />
          Architecture Rail Topology
        </button>
      </div>

      {/* Tab 1: Detailed Telemetry */}
      {activeSubTab === 'telemetry' && (
        <div className="glass-panel" style={{ padding: '24px', borderRadius: '16px' }}>
          <h2 style={{ fontSize: '1.15rem', fontWeight: 600, marginBottom: '16px', color: '#FFFFFF' }}>
            Subsystem Status & Latency Breakdown
          </h2>

          <div style={{ overflowX: 'auto' }}>
            <table className="custom-table">
              <thead>
                <tr>
                  <th>Infrastructure Rail</th>
                  <th>Status</th>
                  <th>Engine / Driver</th>
                  <th>Latency</th>
                  <th>Key Invariant</th>
                </tr>
              </thead>
              <tbody>
                <tr>
                  <td>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '8px', fontWeight: 600 }}>
                      <Zap size={16} color="var(--accent-cyan)" />
                      Bitcoin Lightning Network
                    </div>
                  </td>
                  <td>
                    <span className={`badge ${statusData?.lightning_network.status === 'connected' ? 'badge-emerald' : 'badge-rose'}`}>
                      {statusData?.lightning_network.status || 'Offline'}
                    </span>
                  </td>
                  <td>
                    <span style={{ textTransform: 'uppercase', fontSize: '0.8rem', color: 'var(--accent-cyan)' }}>
                      {statusData?.lightning_network.provider || 'mock'} REST / RPC
                    </span>
                  </td>
                  <td>
                    <span style={{ color: 'var(--accent-emerald)', fontWeight: 600 }}>
                      {statusData?.lightning_network.ping_latency_ms != null ? `${statusData.lightning_network.ping_latency_ms} ms` : 'N/A'}
                    </span>
                  </td>
                  <td style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                    Monotonic State Transitions (Pending → Settled)
                  </td>
                </tr>

                <tr>
                  <td>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '8px', fontWeight: 600 }}>
                      <Database size={16} color="var(--accent-emerald)" />
                      PostgreSQL Double-Entry Ledger
                    </div>
                  </td>
                  <td>
                    <span className={`badge ${statusData?.database.status === 'connected' ? 'badge-emerald' : 'badge-rose'}`}>
                      {statusData?.database.status || 'Offline'}
                    </span>
                  </td>
                  <td>SQLx Connection Pool (v15+)</td>
                  <td>
                    <span style={{ color: 'var(--accent-emerald)', fontWeight: 600 }}>
                      {statusData?.database.ping_latency_ms != null ? `${statusData.database.ping_latency_ms} ms` : 'N/A'}
                    </span>
                  </td>
                  <td style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                    ΣDebits ≡ ΣCredits Conservation (Zero Overdraft)
                  </td>
                </tr>

                <tr>
                  <td>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '8px', fontWeight: 600 }}>
                      <TrendingUp size={16} color="var(--accent-violet)" />
                      HTTP API Ingress Gateway
                    </div>
                  </td>
                  <td>
                    <span className="badge badge-emerald">Active</span>
                  </td>
                  <td>Axum 0.8 / Tokio Async Engine</td>
                  <td>
                    <span style={{ color: 'var(--accent-emerald)', fontWeight: 600 }}>
                      p50: {statusData?.traffic_metrics.latency_p50_ms ?? 0} ms | p95: {statusData?.traffic_metrics.latency_p95_ms ?? 0} ms
                    </span>
                  </td>
                  <td style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                    Composite SHA-256 Idempotency Collision Defense
                  </td>
                </tr>
              </tbody>
            </table>
          </div>

          <div style={{ marginTop: '20px', display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: '0.8rem', color: 'var(--text-dim)' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
              <Clock size={14} />
              Last sample captured at: {lastRefreshed.toLocaleTimeString()}
            </div>
            <span>HavenPay Platform Engine v0.1.0</span>
          </div>
        </div>
      )}

      {/* Tab 2: Live Prometheus Metrics */}
      {activeSubTab === 'prometheus' && (
        <div className="glass-panel" style={{ padding: '24px', borderRadius: '16px' }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '16px', flexWrap: 'wrap', gap: '12px' }}>
            <div>
              <h2 style={{ fontSize: '1.15rem', fontWeight: 600, color: '#FFFFFF' }}>
                Standard Prometheus `/metrics` Exposition
              </h2>
              <p style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                Scrapable text format conforming to OpenMetrics standard for Prometheus & Grafana agents
              </p>
            </div>

            <div style={{ display: 'flex', gap: '10px' }}>
              <input
                type="text"
                placeholder="Filter metrics (e.g., havenpay_)..."
                value={metricsFilter}
                onChange={(e) => setMetricsFilter(e.target.value)}
                style={{
                  background: 'rgba(0, 0, 0, 0.4)',
                  border: '1px solid var(--border-glass)',
                  borderRadius: '8px',
                  padding: '8px 12px',
                  color: '#FFFFFF',
                  fontSize: '0.85rem',
                }}
              />
              <button
                onClick={() => copyToClipboard(metricsText, 'all_metrics')}
                className="btn-secondary"
                style={{ fontSize: '0.8rem', padding: '8px 14px' }}
              >
                {copiedKey === 'all_metrics' ? <Check size={14} color="#10B981" /> : <Copy size={14} />}
                Copy All
              </button>
            </div>
          </div>

          <pre
            style={{
              background: '#070B14',
              border: '1px solid var(--border-glass)',
              borderRadius: '10px',
              padding: '16px',
              color: '#38BDF8',
              fontSize: '0.8rem',
              fontFamily: 'Consolas, monospace',
              overflowX: 'auto',
              maxHeight: '400px',
              lineHeight: '1.6',
            }}
          >
            {filteredMetrics || '# No metrics matching filter'}
          </pre>
        </div>
      )}

      {/* Tab 3: Architecture Topology */}
      {activeSubTab === 'topology' && (
        <div className="glass-panel" style={{ padding: '24px', borderRadius: '16px' }}>
          <h2 style={{ fontSize: '1.15rem', fontWeight: 600, marginBottom: '12px', color: '#FFFFFF' }}>
            Cryptographic & Financial Architecture Topology
          </h2>
          <p style={{ fontSize: '0.85rem', color: 'var(--text-muted)', marginBottom: '20px' }}>
            End-to-end data flow with non-repudiation, transactional outbox isolation, and double-entry consistency
          </p>

          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))',
              gap: '16px',
              textAlign: 'center',
            }}
          >
            <div
              style={{
                background: 'rgba(6, 182, 212, 0.08)',
                border: '1px solid rgba(6, 182, 212, 0.25)',
                padding: '20px',
                borderRadius: '12px',
              }}
            >
              <div style={{ color: 'var(--accent-cyan)', fontWeight: 700, marginBottom: '8px' }}>
                1. Web Client / Mobile
              </div>
              <p style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                FIDO2 / WebAuthn Passkeys, Zero long-lived passwords, SHA-256 Idempotency Key headers
              </p>
            </div>

            <div
              style={{
                background: 'rgba(139, 92, 246, 0.08)',
                border: '1px solid rgba(139, 92, 246, 0.25)',
                padding: '20px',
                borderRadius: '12px',
              }}
            >
              <div style={{ color: 'var(--accent-violet)', fontWeight: 700, marginBottom: '8px' }}>
                2. Axum API Gateway
              </div>
              <p style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                Security Headers (CSP/HSTS), Sliding-window rate limiter, Request ID tracing
              </p>
            </div>

            <div
              style={{
                background: 'rgba(16, 185, 129, 0.08)',
                border: '1px solid rgba(16, 185, 129, 0.25)',
                padding: '20px',
                borderRadius: '12px',
              }}
            >
              <div style={{ color: 'var(--accent-emerald)', fontWeight: 700, marginBottom: '8px' }}>
                3. Double-Entry Ledger
              </div>
              <p style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                Append-only journal entries, 1% Fee to Account 4000, Zero mutable balances
              </p>
            </div>

            <div
              style={{
                background: 'rgba(245, 158, 11, 0.08)',
                border: '1px solid rgba(245, 158, 11, 0.25)',
                padding: '20px',
                borderRadius: '12px',
              }}
            >
              <div style={{ color: '#F59E0B', fontWeight: 700, marginBottom: '8px' }}>
                4. Lightning Provider
              </div>
              <p style={{ fontSize: '0.8rem', color: 'var(--text-muted)' }}>
                LND REST, CLN REST, or Mock Adapter with JIT Liquidity & Webhook DLQ routing
              </p>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
