// Copyright (c) 2026 HavenPay Technologies Limited

import React, { useState, useEffect } from 'react';
import { PolicyRule, FinancialComplianceReport, fetchPolicies, fetchComplianceReport } from '../services/api';
import { SlidersHorizontal, FileText, CheckCircle, AlertTriangle, ShieldCheck, Download } from 'lucide-react';

export const TreasuryAdmin: React.FC = () => {
  const [policies, setPolicies] = useState<PolicyRule[]>([]);
  const [report, setReport] = useState<FinancialComplianceReport | null>(null);
  const [loading, setLoading] = useState<boolean>(true);

  useEffect(() => {
    loadData();
  }, []);

  const loadData = async () => {
    setLoading(true);
    try {
      const pols = await fetchPolicies();
      const rep = await fetchComplianceReport();
      setPolicies(pols);
      setReport(rep);
    } catch (err) {
      console.error(err);
    } finally {
      setLoading(false);
    }
  };

  const handleExportCSV = () => {
    if (!report) return;
    const csvContent = `data:text/csv;charset=utf-8,Category,Value\nAssets,${report.reconciliation.total_assets}\nLiabilities,${report.reconciliation.total_liabilities}\nRevenue,${report.reconciliation.total_revenue}\nBalanced,${report.reconciliation.is_balanced}`;
    const encodedUri = encodeURI(csvContent);
    const link = document.createElement('a');
    link.setAttribute('href', encodedUri);
    link.setAttribute('download', `havenpay_compliance_report_${Date.now()}.csv`);
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
  };

  if (loading) {
    return <div style={{ textAlign: 'center', padding: '40px', color: 'var(--text-muted)' }}>Loading Treasury Controls...</div>;
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '32px' }}>
      
      {/* Overview Cards */}
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))', gap: '16px' }}>
        <div className="glass-panel" style={{ padding: '20px' }}>
          <div style={{ fontSize: '0.875rem', color: 'var(--text-muted)', marginBottom: '8px' }}>Total Assets (Satoshis)</div>
          <div style={{ fontSize: '1.75rem', fontWeight: 800, color: 'var(--accent-cyan)' }}>
            {report?.reconciliation.total_assets.toLocaleString()}
          </div>
        </div>

        <div className="glass-panel" style={{ padding: '20px' }}>
          <div style={{ fontSize: '0.875rem', color: 'var(--text-muted)', marginBottom: '8px' }}>User Liabilities</div>
          <div style={{ fontSize: '1.75rem', fontWeight: 800, color: 'var(--accent-emerald)' }}>
            {report?.reconciliation.total_liabilities.toLocaleString()}
          </div>
        </div>

        <div className="glass-panel" style={{ padding: '20px' }}>
          <div style={{ fontSize: '0.875rem', color: 'var(--text-muted)', marginBottom: '8px' }}>Platform Fee Revenue (1%)</div>
          <div style={{ fontSize: '1.75rem', fontWeight: 800, color: 'var(--accent-violet)' }}>
            {report?.reconciliation.total_revenue.toLocaleString()}
          </div>
        </div>
      </div>

      {/* Financial Compliance Export Header */}
      <div className="glass-panel glass-card-accent" style={{ padding: '24px', display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <div>
          <h3 style={{ fontSize: '1.25rem', fontWeight: 700, marginBottom: '4px', display: 'flex', alignItems: 'center', gap: '8px' }}>
            <FileText size={20} color="var(--accent-cyan)" />
            Regulatory & Financial Compliance Exporter
          </h3>
          <p style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
            Cryptographically timestamped double-entry reconciliation logs for external auditors.
          </p>
        </div>

        <button onClick={handleExportCSV} className="btn-primary">
          <Download size={18} />
          Export Compliance Audit CSV
        </button>
      </div>

      {/* Active Policy Rules Table */}
      <div className="glass-panel" style={{ padding: '24px' }}>
        <h3 style={{ fontSize: '1.125rem', fontWeight: 700, marginBottom: '16px', display: 'flex', alignItems: 'center', gap: '8px' }}>
          <SlidersHorizontal size={18} color="var(--accent-cyan)" />
          Active Treasury Fee Policies & Approval Thresholds
        </h3>

        <table className="custom-table">
          <thead>
            <tr>
              <th>Rule Name</th>
              <th>Min Amount (Sats)</th>
              <th>Fee Basis Points</th>
              <th>Effective Fee</th>
              <th>Multi-Sig Approval Required</th>
            </tr>
          </thead>
          <tbody>
            {policies.map((p) => (
              <tr key={p.id}>
                <td style={{ fontWeight: 600 }}>{p.rule_name}</td>
                <td>{(p.min_amount_msat / 1000).toLocaleString()}</td>
                <td style={{ fontWeight: 700, color: 'var(--accent-cyan)' }}>{p.fee_basis_points} bps</td>
                <td>{(p.fee_basis_points / 100).toFixed(2)}%</td>
                <td>
                  <span className={`badge ${p.requires_approval ? 'badge-rose' : 'badge-emerald'}`}>
                    {p.requires_approval ? '2-of-3 Multi-Sig' : 'Automatic'}
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

    </div>
  );
};