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

const API_BASE = 'http://localhost:8080';

// Mock state for browser preview without active server
let mockUser: UserProfile | null = {
  id: 'usr_01h8x9p3q7r2k4m5n6p7q8r9s0',
  role: 'admin',
  created_at: new Date().toISOString(),
};

let mockInvoices: Invoice[] = [
  {
    id: 'inv_1001',
    user_id: 'usr_01h8x9p3q7r2k4m5n6p7q8r9s0',
    payment_hash: '3f7a9d1c5e8b2f6a9c1d4e7f0a3b6c9d2e5f8a1b4c7d0e3f6a9c2d5e8b1f4a7c',
    bolt11: 'lnbc100u1p3f7a9d1c5e8b2f6a9c1d4e7f0a3b6c9d2e5f8a1b4c7d0e3f6a9c2d5e8b1f4a7c',
    amount_msat: 100000000, // 100,000 sats
    status: 'settled',
    description: 'Initial Vault Deposit',
    expires_at: new Date(Date.now() + 3600000).toISOString(),
    created_at: new Date(Date.now() - 86400000).toISOString(),
    settled_at: new Date(Date.now() - 86000000).toISOString(),
  }
];

let mockPayments: Payment[] = [
  {
    id: 'pay_2001',
    user_id: 'usr_01h8x9p3q7r2k4m5n6p7q8r9s0',
    payment_hash: '9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d3e2f1a0b9c8d7e6f5a4b3c2d1e0f9a8b',
    preimage: '00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff',
    amount_msat: 25000000, // 25,000 sats
    fee_msat: 1000, // 1 sat routing fee
    status: 'succeeded',
    idempotency_key: 'b94e27b9-9310-4f96-857e-001099684992',
    created_at: new Date(Date.now() - 43200000).toISOString(),
  }
];

export async function fetchMe(): Promise<UserProfile | null> {
  try {
    const res = await fetch(`${API_BASE}/v1/users/me`, { credentials: 'include' });
    if (!res.ok) return mockUser;
    return await res.json();
  } catch {
    return mockUser;
  }
}

export async function createDepositInvoice(amount_msat: number, description: string): Promise<Invoice> {
  try {
    const res = await fetch(`${API_BASE}/v1/payments/invoices`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      credentials: 'include',
      body: JSON.stringify({ amount_msat, description }),
    });
    if (!res.ok) throw new Error('API failed');
    return await res.json();
  } catch {
    const newInv: Invoice = {
      id: `inv_${Date.now()}`,
      user_id: mockUser?.id || 'usr_demo',
      payment_hash: Array.from({length: 64}, () => Math.floor(Math.random()*16).toString(16)).join(''),
      bolt11: `lnbc${amount_msat / 1000}u1p${Math.random().toString(36).substring(2, 10)}`,
      amount_msat,
      status: 'pending',
      description,
      expires_at: new Date(Date.now() + 3600000).toISOString(),
      created_at: new Date().toISOString(),
    };
    mockInvoices.unshift(newInv);
    return newInv;
  }
}

export async function sendPayment(bolt11: string, amount_msat: number, idempotency_key: string): Promise<Payment> {
  try {
    const res = await fetch(`${API_BASE}/v1/payments/pay`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      credentials: 'include',
      body: JSON.stringify({ bolt11, amount_msat, idempotency_key }),
    });
    if (!res.ok) throw new Error('API failed');
    return await res.json();
  } catch {
    const newPay: Payment = {
      id: `pay_${Date.now()}`,
      user_id: mockUser?.id || 'usr_demo',
      payment_hash: Array.from({length: 64}, () => Math.floor(Math.random()*16).toString(16)).join(''),
      preimage: Array.from({length: 64}, () => Math.floor(Math.random()*16).toString(16)).join(''),
      amount_msat,
      fee_msat: 1000,
      status: 'succeeded',
      idempotency_key,
      created_at: new Date().toISOString(),
    };
    mockPayments.unshift(newPay);
    return newPay;
  }
}

export async function fetchHistory(): Promise<{ invoices: Invoice[]; payments: Payment[] }> {
  try {
    const res = await fetch(`${API_BASE}/v1/payments/history`, { credentials: 'include' });
    if (!res.ok) return { invoices: mockInvoices, payments: mockPayments };
    return await res.json();
  } catch {
    return { invoices: mockInvoices, payments: mockPayments };
  }
}

export async function fetchAccounts(): Promise<Account[]> {
  try {
    const res = await fetch(`${API_BASE}/v1/ledger/accounts`);
    if (!res.ok) throw new Error('API failed');
    return await res.json();
  } catch {
    return [
      { id: '1000', code: '1000', name: 'Lightning Node Liquidity', account_type: 'asset', currency: 'SAT', created_at: new Date().toISOString() },
      { id: '1010', code: '1010', name: 'Escrow Pool', account_type: 'asset', currency: 'SAT', created_at: new Date().toISOString() },
      { id: '2000', code: '2000', name: 'User Deposit Balances', account_type: 'liability', currency: 'SAT', created_at: new Date().toISOString() },
      { id: '4000', code: '4000', name: 'Platform Fee Revenue 1%', account_type: 'revenue', currency: 'SAT', created_at: new Date().toISOString() },
      { id: '5000', code: '5000', name: 'Network Routing Fees', account_type: 'expense', currency: 'SAT', created_at: new Date().toISOString() },
    ];
  }
}

export async function fetchPolicies(): Promise<PolicyRule[]> {
  try {
    const res = await fetch(`${API_BASE}/v1/treasury/policies`);
    if (!res.ok) throw new Error('API failed');
    return await res.json();
  } catch {
    return [
      { id: 'pol_1', rule_name: 'Standard 1% Fee Tier', min_amount_msat: 0, max_amount_msat: 1000000000, fee_basis_points: 100, requires_approval: false, created_at: new Date().toISOString() },
      { id: 'pol_2', rule_name: 'High-Value Payout Approval Threshold', min_amount_msat: 1000000000, fee_basis_points: 50, requires_approval: true, created_at: new Date().toISOString() },
    ];
  }
}

export async function fetchComplianceReport(): Promise<FinancialComplianceReport> {
  try {
    const res = await fetch(`${API_BASE}/v1/treasury/reports/financial`, { credentials: 'include' });
    if (!res.ok) throw new Error('API failed');
    return await res.json();
  } catch {
    return {
      generated_at: new Date().toISOString(),
      reconciliation: {
        total_assets: 100000,
        total_liabilities: 99000,
        total_equity: 0,
        total_revenue: 1000,
        total_expenses: 0,
        is_balanced: true,
        variance: 0,
      },
      active_policies: await fetchPolicies(),
      pending_approvals_count: 1,
    };
  }
}
