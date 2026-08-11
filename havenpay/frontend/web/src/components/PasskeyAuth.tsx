// Copyright (c) 2026 HavenPay Technologies Limited

import React, { useState } from 'react';
import { Fingerprint, Zap, KeyRound, Shield, ArrowRight } from 'lucide-react';
import { registerPasskey, authenticatePasskey } from '../services/passkey';

interface PasskeyAuthProps {
  onLoginSuccess: () => void;
}

export const PasskeyAuth: React.FC<PasskeyAuthProps> = ({ onLoginSuccess }) => {
  const [isRegister, setIsRegister] = useState<boolean>(false);
  const [username, setUsername] = useState<string>('satoshi');
  const [loading, setLoading] = useState<boolean>(false);
  const [message, setMessage] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setMessage(null);

    try {
      const res = isRegister
        ? await registerPasskey(username)
        : await authenticatePasskey(username);

      setMessage(res.message);
      setTimeout(() => {
        onLoginSuccess();
      }, 800);
    } catch (err: any) {
      setMessage(err.message || 'Passkey ceremony failed');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div style={{
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      minHeight: '80vh',
      padding: '16px'
    }}>
      <div className="glass-panel glass-card-accent" style={{ width: '100%', maxWidth: '440px', padding: '32px' }}>
        
        <div style={{ textAlign: 'center', marginBottom: '28px' }}>
          <div style={{
            background: 'linear-gradient(135deg, #06B6D4, #0284C7)',
            width: '56px',
            height: '56px',
            borderRadius: '16px',
            display: 'inline-flex',
            alignItems: 'center',
            justifyContent: 'center',
            boxShadow: '0 6px 20px rgba(6, 182, 212, 0.4)',
            marginBottom: '16px'
          }}>
            <Fingerprint size={32} color="#FFFFFF" />
          </div>
          <h2 style={{ fontSize: '1.75rem', fontWeight: 800, marginBottom: '6px' }}>
            {isRegister ? 'Create HavenPay Vault' : 'Passkey Authentication'}
          </h2>
          <p style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>
            Hardware-Bound Passwordless WebAuthn
          </p>
        </div>

        <form onSubmit={handleSubmit} style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
          <div>
            <label style={{ fontSize: '0.875rem', color: 'var(--text-muted)', marginBottom: '6px', display: 'block' }}>
              Username / Identity Handle
            </label>
            <input
              type="text"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              placeholder="e.g. satoshi"
              style={{
                width: '100%',
                padding: '12px',
                borderRadius: '10px',
                background: 'rgba(0,0,0,0.3)',
                border: '1px solid var(--border-glass)',
                color: '#FFFFFF',
                fontSize: '1rem',
                fontWeight: 600
              }}
              required
            />
          </div>

          <button type="submit" className="btn-primary" disabled={loading} style={{ width: '100%', justifyContent: 'center', padding: '14px', marginTop: '8px' }}>
            <Fingerprint size={20} />
            {loading ? 'Performing WebAuthn Ceremony...' : isRegister ? 'Register New Passkey' : 'Authenticate with Passkey'}
          </button>
        </form>

        {message && (
          <div style={{
            marginTop: '16px',
            padding: '12px',
            borderRadius: '10px',
            background: 'rgba(16, 185, 129, 0.15)',
            border: '1px solid rgba(16, 185, 129, 0.3)',
            color: 'var(--accent-emerald)',
            fontSize: '0.875rem',
            textAlign: 'center'
          }}>
            {message}
          </div>
        )}

        <div style={{ marginTop: '24px', textAlign: 'center' }}>
          <button
            onClick={() => setIsRegister(!isRegister)}
            style={{
              background: 'none',
              border: 'none',
              color: 'var(--accent-cyan)',
              fontSize: '0.875rem',
              fontWeight: 600,
              cursor: 'pointer',
              display: 'inline-flex',
              alignItems: 'center',
              gap: '4px'
            }}
          >
            {isRegister ? 'Already registered? Authenticate' : 'New to HavenPay? Create Vault'}
            <ArrowRight size={14} />
          </button>
        </div>

        <div style={{ marginTop: '24px', paddingTop: '16px', borderTop: '1px solid var(--border-glass)', textAlign: 'center', fontSize: '0.75rem', color: 'var(--text-dim)' }}>
          <Shield size={12} style={{ display: 'inline', marginRight: '4px' }} />
          FIPS 140-2 Secure Enclave Protected
        </div>

      </div>
    </div>
  );
};