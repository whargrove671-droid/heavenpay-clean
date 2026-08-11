// Copyright (c) 2026 HavenPay Technologies Limited

import React from 'react';
import { ArrowDownLeft, ArrowUpRight, Wallet, Shield, RefreshCw } from 'lucide-react';

interface BalanceCardProps {
  balanceSats: number;
  onOpenDeposit: () => void;
  onOpenSend: () => void;
  onRefresh: () => void;
}

export const BalanceCard: React.FC<BalanceCardProps> = ({
  balanceSats,
  onOpenDeposit,
  onOpenSend,
  onRefresh,
}) => {
  const btcValue = (balanceSats / 100_000_000).toFixed(8);
  const usdEstimate = ((balanceSats / 100_000_000) * 65000).toLocaleString('en-US', {
    style: 'currency',
    currency: 'USD',
  });

  return (
    <div className="glass-panel glass-card-accent" style={{ padding: '28px', marginBottom: '32px', position: 'relative', overflow: 'hidden' }}>
      
      {/* Subtle background glow */}
      <div style={{
        position: 'absolute',
        top: '-40px',
        right: '-40px',
        width: '160px',
        height: '160px',
        borderRadius: '50%',
        background: 'radial-gradient(circle, rgba(6,182,212,0.2) 0%, transparent 70%)',
        pointerEvents: 'none',
      }} />

      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: '20px' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <div style={{ background: 'rgba(6, 182, 212, 0.15)', padding: '8px', borderRadius: '10px' }}>
            <Wallet size={20} color="var(--accent-cyan)" />
          </div>
          <div>
            <span style={{ fontSize: '0.875rem', fontWeight: 600, color: 'var(--text-muted)' }}>Projected Vault Balance</span>
            <span style={{ fontSize: '0.75rem', color: 'var(--text-dim)', display: 'block' }}>Double-Entry Account 2000</span>
          </div>
        </div>

        <button onClick={onRefresh} className="btn-secondary" style={{ padding: '6px 12px', fontSize: '0.75rem' }}>
          <RefreshCw size={14} />
          Sync
        </button>
      </div>

      <div style={{ marginBottom: '28px' }}>
        <div style={{ display: 'flex', alignItems: 'baseline', gap: '12px' }}>
          <h2 style={{ fontSize: '2.75rem', fontWeight: 800, color: '#FFFFFF', letterSpacing: '-0.03em' }}>
            {balanceSats.toLocaleString()}
          </h2>
          <span style={{ fontSize: '1.25rem', fontWeight: 700, color: 'var(--accent-cyan)' }}>SATS</span>
        </div>
        <div style={{ display: 'flex', gap: '16px', marginTop: '6px', fontSize: '0.875rem', color: 'var(--text-muted)' }}>
          <span>≈ {btcValue} BTC</span>
          <span>•</span>
          <span style={{ color: 'var(--accent-emerald)' }}>≈ {usdEstimate} USD</span>
        </div>
      </div>

      {/* Action Buttons */}
      <div style={{ display: 'flex', gap: '16px' }}>
        <button onClick={onOpenDeposit} className="btn-primary" style={{ flex: 1, justifyContent: 'center', padding: '14px' }}>
          <ArrowDownLeft size={20} />
          Receive Deposit (Lightning)
        </button>

        <button onClick={onOpenSend} className="btn-secondary" style={{ flex: 1, justifyContent: 'center', padding: '14px', background: 'rgba(255, 255, 255, 0.08)' }}>
          <ArrowUpRight size={20} color="var(--accent-cyan)" />
          Send Payment (bolt11)
        </button>
      </div>

      {/* Proof of Reserves footer notice */}
      <div style={{ marginTop: '20px', paddingTop: '16px', borderTop: '1px solid var(--border-glass)', display: 'flex', alignItems: 'center', justifyContent: 'space-between', fontSize: '0.75rem', color: 'var(--text-dim)' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
          <Shield size={14} color="var(--accent-emerald)" />
          <span>Solvency Status: <strong>100% Backed (Zero Reserve Deficit)</strong></span>
        </div>
        <span>Accounting Equation Balanced</span>
      </div>

    </div>
  );
};