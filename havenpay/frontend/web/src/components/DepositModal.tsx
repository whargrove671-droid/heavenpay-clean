// Copyright (c) 2026 HavenPay Technologies Limited

import React, { useState } from 'react';
import { X, Copy, Check, Zap, QrCode } from 'lucide-react';
import { createDepositInvoice, Invoice } from '../services/api';

interface DepositModalProps {
  isOpen: boolean;
  onClose: () => void;
  onInvoiceCreated: () => void;
}

export const DepositModal: React.FC<DepositModalProps> = ({ isOpen, onClose, onInvoiceCreated }) => {
  const [sats, setSats] = useState<number>(10000);
  const [memo, setMemo] = useState<string>('HavenPay Liquidity Deposit');
  const [invoice, setInvoice] = useState<Invoice | null>(null);
  const [loading, setLoading] = useState<boolean>(false);
  const [copied, setCopied] = useState<boolean>(false);

  if (!isOpen) return null;

  const handleGenerate = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    try {
      const msats = sats * 1000;
      const inv = await createDepositInvoice(msats, memo);
      setInvoice(inv);
      onInvoiceCreated();
    } catch (err) {
      console.error(err);
    } finally {
      setLoading(false);
    }
  };

  const handleCopy = () => {
    if (invoice?.bolt11) {
      navigator.clipboard.writeText(invoice.bolt11);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    }
  };

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="glass-panel modal-content" style={{ padding: '24px' }} onClick={(e) => e.stopPropagation()}>
        
        {/* Header */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: '20px' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
            <Zap size={20} color="var(--accent-cyan)" />
            <h3 style={{ fontSize: '1.25rem', fontWeight: 700 }}>Receive Lightning Deposit</h3>
          </div>
          <button onClick={onClose} className="btn-secondary" style={{ padding: '6px' }}>
            <X size={18} />
          </button>
        </div>

        {!invoice ? (
          <form onSubmit={handleGenerate} style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
            <div>
              <label style={{ fontSize: '0.875rem', color: 'var(--text-muted)', marginBottom: '6px', display: 'block' }}>
                Amount (Satoshis)
              </label>
              <input
                type="number"
                min="1000"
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
              <span style={{ fontSize: '0.75rem', color: 'var(--text-dim)', marginTop: '4px', display: 'block' }}>
                = {(sats * 1000).toLocaleString()} millisatoshis
              </span>
            </div>

            <div>
              <label style={{ fontSize: '0.875rem', color: 'var(--text-muted)', marginBottom: '6px', display: 'block' }}>
                Description / Memo
              </label>
              <input
                type="text"
                value={memo}
                onChange={(e) => setMemo(e.target.value)}
                style={{
                  width: '100%',
                  padding: '12px',
                  borderRadius: '10px',
                  background: 'rgba(0,0,0,0.3)',
                  border: '1px solid var(--border-glass)',
                  color: '#FFFFFF',
                  fontSize: '0.875rem'
                }}
                required
              />
            </div>

            <button type="submit" className="btn-primary" disabled={loading} style={{ width: '100%', justifyContent: 'center', padding: '12px', marginTop: '8px' }}>
              {loading ? 'Generating Invoice...' : 'Generate Invoice'}
            </button>
          </form>
        ) : (
          <div style={{ textAlign: 'center' }}>
            {/* Visual QR Code Display Container */}
            <div style={{
              background: '#FFFFFF',
              padding: '20px',
              borderRadius: '16px',
              display: 'inline-block',
              marginBottom: '16px',
              boxShadow: '0 8px 24px rgba(0,0,0,0.4)'
            }}>
              <QrCode size={160} color="#0B0F19" />
            </div>

            <div style={{ marginBottom: '16px' }}>
              <span style={{ fontSize: '0.875rem', color: 'var(--text-muted)' }}>Amount: </span>
              <strong style={{ fontSize: '1.125rem', color: 'var(--accent-cyan)' }}>{(invoice.amount_msat / 1000).toLocaleString()} SATS</strong>
            </div>

            {/* BOLT11 Invoice Text */}
            <div style={{
              background: 'rgba(0,0,0,0.4)',
              padding: '12px',
              borderRadius: '10px',
              border: '1px solid var(--border-glass)',
              fontSize: '0.75rem',
              wordBreak: 'break-all',
              fontFamily: 'monospace',
              color: 'var(--text-muted)',
              marginBottom: '16px',
              maxHeight: '80px',
              overflowY: 'auto'
            }}>
              {invoice.bolt11}
            </div>

            <div style={{ display: 'flex', gap: '12px' }}>
              <button onClick={handleCopy} className="btn-primary" style={{ flex: 1, justifyContent: 'center' }}>
                {copied ? <Check size={18} /> : <Copy size={18} />}
                {copied ? 'Copied!' : 'Copy Invoice String'}
              </button>
              <button onClick={() => setInvoice(null)} className="btn-secondary">
                New Invoice
              </button>
            </div>
          </div>
        )}

      </div>
    </div>
  );
};