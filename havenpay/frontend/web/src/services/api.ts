//! Type-safe API client for HavenPay backend services.

export interface UserProfile {
  id: string;
  role: 'admin' | 'user';
  created_at: string;
}

export interface AccountBalance {
  account_id: string;
  balance_minor: number; // satoshis
}

export interface Account {
  id: string;
  code: string;
  name: string;
  account_type: 'asset' | 'liability' | 'equity' | 'revenue' | 'expense';
  currency: string;
  created_at: string;
}

export interface Invoice {
  id: string;
  user_id: string;
  payment_hash: string;
  bolt11: string;
  amount_msat: number;
  status: 'pending' | 'settled' | 'expired' | 'cancelled';
  description: string;
  expires_at: string;
  created_at: string;
  settled_at?: string;
}

export interface Payment {
  id: string;
  user_id: string;
  payment_hash: string;
  preimage?: string;
  amount_msat: number;
  fee_msat: number;
  status: 'pending' | 'succeeded' | 'failed';
  failure_reason?: string;
  idempotency_key: string;
  created_at: string;
}

export interface PolicyRule {
  id: string;
  rule_name: string;
  min_amount_msat: number;
  max_amount_msat?: number;
  fee_basis_points: number;
  requires_approval: boolean;
  created_at: string;
}

export interface ApprovalRequest {
  id: string;
  requester_id: string;
  action_type: string;
  payload_json: any;
  required_approvals: number;
  current_approvals: number;
  status: 'pending' | 'approved' | 'rejected' | 'expired';
  created_at: string;
  expires_at: string;
}

export interface FinancialComplianceReport {
  generated_at: string;
  reconciliation: {
    total_assets: number;
    total_liabilities: number;
    total_equity: number;
    total_revenue: number;
    total_expenses: number;
    is_balanced: boolean;
    variance: number;
  };
  active_policies: PolicyRule[];
  pending_approvals_count: number;
}

const API_BASE = (typeof import.meta !== 'undefined' && import.meta.env && import.meta.env.VITE_API_BASE_URL)
  ? import.meta.env.VITE_API_BASE_URL
  : (typeof process !== 'undefined' && process.env?.NODE_ENV === 'production'
      ? (() => { throw new Error('VITE_API_BASE_URL environment variable is required in production'); })()
      : 'http://localhost:8080');

export async function fetchMe(): Promise<UserProfile | null> {
  const res = await fetch(`${API_BASE}/v1/users/me`, { credentials: 'include' });
  if (!res.ok) return null;
  return await res.json();
}

export async function createDepositInvoice(amount_msat: number, description: string, idempotency_key?: string): Promise<Invoice> {
  const key = idempotency_key || (typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : `idem_${Date.now()}_${Math.random()}`);
  const res = await fetch(`${API_BASE}/v1/payments/invoices`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      'Idempotency-Key': key,
    },
    credentials: 'include',
    body: JSON.stringify({ amount_msat, description, idempotency_key: key }),
  });
  if (!res.ok) {
    const errorBody = await res.json().catch(() => ({}));
    throw new Error(errorBody.error?.message || 'Failed to create invoice');
  }
  return await res.json();
}

export async function sendPayment(bolt11: string, amount_msat: number, idempotency_key: string): Promise<Payment> {
  const res = await fetch(`${API_BASE}/v1/payments/pay`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      'Idempotency-Key': idempotency_key,
    },
    credentials: 'include',
    body: JSON.stringify({ bolt11, amount_msat, idempotency_key }),
  });
  if (!res.ok) {
    const errorBody = await res.json().catch(() => ({}));
    throw new Error(errorBody.error?.message || 'Failed to send payment');
  }
  return await res.json();
}

export async function fetchHistory(): Promise<{ invoices: Invoice[]; payments: Payment[] }> {
  const res = await fetch(`${API_BASE}/v1/payments/history`, { credentials: 'include' });
  if (!res.ok) {
    const errorBody = await res.json().catch(() => ({}));
    throw new Error(errorBody.error?.message || 'Failed to fetch payment history');
  }
  return await res.json();
}

export async function fetchAccounts(): Promise<Account[]> {
  const res = await fetch(`${API_BASE}/v1/ledger/accounts`, { credentials: 'include' });
  if (!res.ok) throw new Error('Failed to fetch accounts');
  return await res.json();
}

export async function fetchPolicies(): Promise<PolicyRule[]> {
  const res = await fetch(`${API_BASE}/v1/treasury/policies`, { credentials: 'include' });
  if (!res.ok) throw new Error('Failed to fetch policies');
  return await res.json();
}

export async function fetchComplianceReport(): Promise<FinancialComplianceReport> {
  const res = await fetch(`${API_BASE}/v1/treasury/reports/financial`, { credentials: 'include' });
  if (!res.ok) throw new Error('Failed to fetch compliance report');
  return await res.json();
}
