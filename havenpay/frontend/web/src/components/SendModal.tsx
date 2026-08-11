// Copyright (c) 2026 HavenPay Technologies Limited

import React, { useState } from 'react';
import { X, Send, AlertCircle, CheckCircle2 } from 'lucide-react';
import { sendPayment, Payment } from '../services/api';

interface SendModalProps {
  isOpen: boolean;
  onClose: () => void;
  onPaymentComplete: () => void;
}

export const SendModal: React.FC<SendModalProps> = ({ isOpen, onClose, onPaymentComplete }) => {
  const [bolt11, setBolt11] = useState<string>('');
  const [sats, setSats] = useState<number>(5000);
  const [loading, setLoading] = useState<boolean>(false);
  const [result, setResult] = useState<Payment | null>(null);
  const [error, setError] = useState<string | null>(null);

  if (!isOpen) return null;

  const handleSend = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setError(null);
    try {
      const msats = sats * 1000;
      // Client-side idempotency key generation
      const idempotencyKey = crypto.randomUUID();
      const pay = await sendPayment(bolt11 || 'lnbc500u1p_demo', msats, idempotencyKey);
      setResult(pay);
      onPaymentComplete();
    } catch (err: any) {
      setError(err.message || 'Payment execution failed');
    } finally {
      setLoading(false);
    }
  };

  const feeSats = Math.floor(sats * 0.01);

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="glass-panel modal-content" style={{ padding: '24px' }} onClick={(e) => e.stopPropagation()}>
        
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: '20px' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
            <Send size={20} color="var(--accent-cyan)" />
            <h3 style={{ fontSize: '1.25rem', fontWeight: 700 }}>Send Lightning Payment</h3>
          </div>
          <button onClick={onClose} className="btn-secondary" style={{ padding: '6px' }}>
            <X size={18} />
          </button>
        </div>

        {!result ? (
          <form onSubmit={handleSend} style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
            <div>
              <label style={{ fontSize: '0.875rem', color: 'var(--text-muted)', marginBottom: '6px', display: 'block' }}>
                Invoice String (BOLT11)
              </label>
              <textarea
                value={bolt11}
                onChange={(e) => setBolt11(e.target.value)}
                placeholder="lnbc..."
                rows={3}
                style={{
                  width: '100%',
                  padding: '12px',
                  borderRadius: '10px',
                  background: 'rgba(0,0,0,0.3)',
                  border: '1px solid var(--border-glass)',
                  color: '#FFFFFF',
                  fontSize: '0.875rem',
                  fontFamily: 'monospace',
                  resize: 'none'
                }}
                required
              />
            </div>

            <div>
              <label style={{ fontSize: '0.875rem', color: 'var(--text-muted)', marginBottom: '6px', display: 'block' }}>
                Amount to Send (Satoshis)
              </label>
              <input
                type="number"
                min="100"
                value={sats}
                onChange={(e) => setSats(Number(e.target.value))}
                style={{
                  width: '100%',
                  padding: '12px',
                  borderRadius: '10px',
                  background: 'rgba(0,0,0,0.3)',
                  border: '1px solid var(--border-glass)',
                  color: '#FFFFFF',
                  fontSize: '1.125rem',
                  fontWeight: 600
                }}
                required
              />
            </div>

            {/* Fee Transparency Box */}
            <div style={{
              background: 'rgba(6, 182, 212, 0.08)',
              border: '1px solid var(--border-glass-accent)',
              borderRadius: '10px',
              padding: '12px',
              fontSize: '0.8125rem'
            }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', color: 'var(--text-muted)', marginBottom: '4px' }}>
                <span>Subtotal:</span>
                <span>{sats.toLocaleString()} SATS</span>
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', color: 'var(--text-muted)', marginBottom: '4px' }}>
                <span>Transparent Platform Fee (1%):</span>
                <span>{feeSats.toLocaleString()} SATS</span>
              </div>
              <div style={{ display: 'flex', justifyContent: 'space-between', fontWeight: 700, color: '#FFFFFF', paddingTop: '6px', borderTop: '1px solid rgba(255,255,255,0.1)' }}>
                <span>Total Debit:</span>
                <span>{(sats + feeSats).toLocaleString()} SATS</span>
              </div>
            </div>

            {error && (
              <div style={{ color: 'var(--accent-rose)', fontSize: '0.875rem', display: 'flex', alignItems: 'center', gap: '6px' }}>
                <AlertCircle size={16} />
                {error}
              </div>
            )}

            <button type="submit" className="btn-primary" disabled={loading} style={{ width: '100%', justifyContent: 'center', padding: '12px', marginTop: '8px' }}>
              {loading ? 'Executing Settlement...' : 'Pay Invoice Now'}
            </button>
          </form>
        ) : (
          <div style={{ textAlign: 'center', padding: '16px 0' }}>
            <div style={{
              background: 'rgba(16, 185, 129, 0.15)',
              padding: '16px',
              borderRadius: '50%',
              display: 'inline-flex',
              marginBottom: '16px'
            }}>
              <CheckCircle2 size={48} color="var(--accent-emerald)" />
            </div>

            <h4 style={{ fontSize: '1.25rem', fontWeight: 700, marginBottom: '8px' }}>Payment Dispatched</h4>
            <p style={{ fontSize: '0.875rem', color: 'var(--text-muted)', marginBottom: '20px' }}>
              Preimage confirmed and double-entry ledger entry updated.
            </p>

            <button onClick={onClose} className="btn-primary" style={{ width: '100%', justifyContent: 'center' }}>
              Done
            </button>
          </div>
        )}

      </div>
    </div>
  );
};