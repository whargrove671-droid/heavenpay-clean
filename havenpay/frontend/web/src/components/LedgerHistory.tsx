// Copyright (c) 2026 HavenPay Technologies Limited

import React from 'react';
import { Invoice, Payment, Account } from '../services/api';
import { ArrowDownLeft, ArrowUpRight, ShieldCheck, Hash } from 'lucide-react';

interface LedgerHistoryProps {
  invoices: Invoice[];
  payments: Payment[];
  accounts: Account[];
}

export const LedgerHistory: React.FC<LedgerHistoryProps> = ({ invoices, payments, accounts }) => {
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: '32px' }}>
      
      {/* Chart of Accounts Summary */}
      <div className="glass-panel" style={{ padding: '24px' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '10px', marginBottom: '16px' }}>
          <ShieldCheck size={20} color="var(--accent-cyan)" />
          <h3 style={{ fontSize: '1.125rem', fontWeight: 700 }}>Chart of Accounts Structure</h3>
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(200px, 1fr))', gap: '12px' }}>
          {accounts.map((acc) => (
            <div key={acc.id} style={{
              background: 'rgba(0,0,0,0.3)',
              border: '1px solid var(--border-glass)',
              borderRadius: '12px',
              padding: '12px 16px'
            }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '4px' }}>
                <span style={{ fontFamily: 'monospace', fontWeight: 700, color: 'var(--accent-cyan)' }}>#{acc.code}</span>
                <span className={`badge ${acc.account_type === 'asset' ? 'badge-cyan' : acc.account_type === 'liability' ? 'badge-emerald' : 'badge-violet'}`}>
                  {acc.account_type}
                </span>
              </div>
              <div style={{ fontSize: '0.875rem', fontWeight: 600 }}>{acc.name}</div>
            </div>
          ))}
        </div>
      </div>

      {/* Transactions & Invoices Table */}
      <div className="glass-panel" style={{ padding: '24px' }}>
        <h3 style={{ fontSize: '1.125rem', fontWeight: 700, marginBottom: '16px' }}>Double-Entry Journal & Settlements</h3>

        <table className="custom-table">
          <thead>
            <tr>
              <th>Type</th>
              <th>Hash / Idempotency Key</th>
              <th>Amount (Sats)</th>
              <th>Status</th>
              <th>Legs (Debit / Credit)</th>
              <th>Timestamp</th>
            </tr>
          </thead>
          <tbody>
            {invoices.map((inv) => (
              <tr key={inv.id}>
                <td>
                  <span style={{ display: 'flex', alignItems: 'center', gap: '6px', color: 'var(--accent-emerald)', fontWeight: 600 }}>
                    <ArrowDownLeft size={16} />
                    Inbound Deposit
                  </span>
                </td>
                <td>
                  <span style={{ fontFamily: 'monospace', fontSize: '0.75rem', color: 'var(--text-muted)' }}>
                    {inv.payment_hash.substring(0, 16)}...
                  </span>
                </td>
                <td style={{ fontWeight: 700, color: '#FFFFFF' }}>
                  +{(inv.amount_msat / 1000).toLocaleString()}
                </td>
                <td>
                  <span className={`badge ${inv.status === 'settled' ? 'badge-emerald' : 'badge-cyan'}`}>
                    {inv.status}
                  </span>
                </td>
                <td style={{ fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                  Db #1000 (Liquidity) / Cr #2000 (User)
                </td>
                <td style={{ fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                  {new Date(inv.created_at).toLocaleTimeString()}
                </td>
              </tr>
            ))}

            {payments.map((pay) => (
              <tr key={pay.id}>
                <td>
                  <span style={{ display: 'flex', alignItems: 'center', gap: '6px', color: 'var(--accent-cyan)', fontWeight: 600 }}>
                    <ArrowUpRight size={16} />
                    Outbound Payment
                  </span>
                </td>
                <td>
                  <span style={{ fontFamily: 'monospace', fontSize: '0.75rem', color: 'var(--text-muted)' }}>
                    {pay.idempotency_key.substring(0, 16)}...
                  </span>
                </td>
                <td style={{ fontWeight: 700, color: '#FFFFFF' }}>
                  -{(pay.amount_msat / 1000).toLocaleString()}
                </td>
                <td>
                  <span className={`badge ${pay.status === 'succeeded' ? 'badge-emerald' : 'badge-rose'}`}>
                    {pay.status}
                  </span>
                </td>
                <td style={{ fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                  Db #2000 (User) / Cr #1000 (Liquidity)
                </td>
                <td style={{ fontSize: '0.75rem', color: 'var(--text-dim)' }}>
                  {new Date(pay.created_at).toLocaleTimeString()}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

    </div>
  );
};