// Copyright (c) 2026 HavenPay Technologies Limited

import React from 'react';
import { Zap, ShieldCheck, User, LogOut, LayoutDashboard, SlidersHorizontal, Activity } from 'lucide-react';
import { UserProfile } from '../services/api';

interface NavbarProps {
  user: UserProfile | null;
  activeTab: 'wallet' | 'ledger' | 'network' | 'admin';
  setActiveTab: (tab: 'wallet' | 'ledger' | 'network' | 'admin') => void;
  onLogout: () => void;
}

export const Navbar: React.FC<NavbarProps> = ({ user, activeTab, setActiveTab, onLogout }) => {
  return (
    <header className="glass-panel" style={{ padding: '16px 24px', marginBottom: '32px', borderRadius: '20px' }}>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        
        {/* Brand logo & tagline */}
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
          <div style={{
            background: 'linear-gradient(135deg, #06B6D4, #0284C7)',
            padding: '10px',
            borderRadius: '12px',
            boxShadow: '0 4px 14px rgba(6, 182, 212, 0.4)'
          }}>
            <Zap size={24} color="#FFFFFF" />
          </div>
          <div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
              <span className="brand-font" style={{ fontSize: '1.25rem', fontWeight: 800, color: '#FFFFFF' }}>HAVENPAY</span>
              <span className="badge badge-emerald">
                <span style={{ width: 6, height: 6, borderRadius: '50%', background: '#10B981', display: 'inline-block' }}></span>
                Mainnet Node
              </span>
            </div>
            <p style={{ fontSize: '0.75rem', color: 'var(--text-muted)' }}>Sovereign Lightning Settlement Engine</p>
          </div>
        </div>

        {/* Navigation Tabs */}
        <nav style={{ display: 'flex', gap: '8px' }}>
          <button
            onClick={() => setActiveTab('wallet')}
            className={`btn-secondary ${activeTab === 'wallet' ? 'glass-card-accent' : ''}`}
            style={{
              background: activeTab === 'wallet' ? 'rgba(6, 182, 212, 0.15)' : 'transparent',
              color: activeTab === 'wallet' ? 'var(--accent-cyan)' : 'var(--text-muted)',
              border: activeTab === 'wallet' ? '1px solid var(--accent-cyan)' : '1px solid transparent'
            }}
          >
            <LayoutDashboard size={18} />
            Wallet & Payments
          </button>

          <button
            onClick={() => setActiveTab('ledger')}
            className={`btn-secondary ${activeTab === 'ledger' ? 'glass-card-accent' : ''}`}
            style={{
              background: activeTab === 'ledger' ? 'rgba(6, 182, 212, 0.15)' : 'transparent',
              color: activeTab === 'ledger' ? 'var(--accent-cyan)' : 'var(--text-muted)',
              border: activeTab === 'ledger' ? '1px solid var(--accent-cyan)' : '1px solid transparent'
            }}
          >
            <ShieldCheck size={18} />
            Double-Entry Ledger
          </button>

          <button
            onClick={() => setActiveTab('network')}
            className={`btn-secondary ${activeTab === 'network' ? 'glass-card-accent' : ''}`}
            style={{
              background: activeTab === 'network' ? 'rgba(6, 182, 212, 0.15)' : 'transparent',
              color: activeTab === 'network' ? 'var(--accent-cyan)' : 'var(--text-muted)',
              border: activeTab === 'network' ? '1px solid var(--accent-cyan)' : '1px solid transparent'
            }}
          >
            <Activity size={18} />
            Network & Telemetry
          </button>

          {user?.role === 'admin' && (
            <button
              onClick={() => setActiveTab('admin')}
              className={`btn-secondary ${activeTab === 'admin' ? 'glass-card-accent' : ''}`}
              style={{
                background: activeTab === 'admin' ? 'rgba(139, 92, 246, 0.15)' : 'transparent',
                color: activeTab === 'admin' ? 'var(--accent-violet)' : 'var(--text-muted)',
                border: activeTab === 'admin' ? '1px solid var(--accent-violet)' : '1px solid transparent'
              }}
            >
              <SlidersHorizontal size={18} />
              Treasury & Admin
            </button>
          )}
        </nav>

        {/* User profile info & Logout */}
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
          <div style={{ textAlign: 'right' }}>
            <div style={{ fontSize: '0.875rem', fontWeight: 600, display: 'flex', alignItems: 'center', gap: '6px', justifyContent: 'flex-end' }}>
              <User size={14} color="var(--accent-cyan)" />
              {user?.role === 'admin' ? 'Administrator' : 'Verified User'}
            </div>
            <span style={{ fontSize: '0.7rem', color: 'var(--text-dim)' }}>Passkey WebAuthn Secured</span>
          </div>

          <button onClick={onLogout} className="btn-secondary" style={{ padding: '8px 12px' }} title="Sign Out">
            <LogOut size={16} />
          </button>
        </div>

      </div>
    </header>
  );
};