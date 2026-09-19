// Copyright (c) 2026 HavenPay Technologies Limited

import React, { useState, useEffect } from 'react';
import { Navbar } from './components/Navbar';
import { BalanceCard } from './components/BalanceCard';
import { DepositModal } from './components/DepositModal';
import { SendModal } from './components/SendModal';
import { LedgerHistory } from './components/LedgerHistory';
import { PasskeyAuth } from './components/PasskeyAuth';
import { TreasuryAdmin } from './components/TreasuryAdmin';
import { NetworkDashboard } from './components/NetworkDashboard';
import {
  UserProfile,
  Account,
  Invoice,
  Payment,
  fetchMe,
  fetchHistory,
  fetchAccounts,
  getAuthToken,
  setAuthToken,
} from './services/api';

export const App: React.FC = () => {
  const [user, setUser] = useState<UserProfile | null>(null);
  const [isAuthenticated, setIsAuthenticated] = useState<boolean>(() => !!getAuthToken());
  const [activeTab, setActiveTab] = useState<'wallet' | 'ledger' | 'network' | 'admin'>('wallet');

  const [invoices, setInvoices] = useState<Invoice[]>([]);
  const [payments, setPayments] = useState<Payment[]>([]);
  const [accounts, setAccounts] = useState<Account[]>([]);

  const [isDepositOpen, setIsDepositOpen] = useState<boolean>(false);
  const [isSendOpen, setIsSendOpen] = useState<boolean>(false);

  useEffect(() => {
    if (isAuthenticated) {
      loadInitialData();
    }
  }, [isAuthenticated]);

  const loadInitialData = async () => {
    try {
      const u = await fetchMe();
      if (u) {
        setUser(u);
      }
      const history = await fetchHistory();
      setInvoices(history.invoices);
      setPayments(history.payments);

      const accs = await fetchAccounts();
      setAccounts(accs);
    } catch {
      // Initial data is optional until the user has authenticated.
    }
  };

  const calculateBalanceSats = (): number => {
    const depositTotal = invoices
      .filter((i) => i.status === 'settled')
      .reduce((sum, i) => sum + i.amount_msat / 1000, 0);

    const paymentTotal = payments
      .filter((p) => p.status === 'succeeded')
      .reduce((sum, p) => sum + p.amount_msat / 1000, 0);

    return Math.max(0, depositTotal - paymentTotal);
  };

  const handleLogout = () => {
    setAuthToken(null);
    setUser(null);
    setIsAuthenticated(false);
  };

  if (!isAuthenticated) {
    return <PasskeyAuth onLoginSuccess={() => setIsAuthenticated(true)} />;
  }

  return (
    <div style={{ maxWidth: '1200px', margin: '0 auto', padding: '24px 16px' }}>
      
      {/* Top Navigation */}
      <Navbar
        user={user}
        activeTab={activeTab}
        setActiveTab={setActiveTab}
        onLogout={handleLogout}
      />

      {/* Main Tab Content */}
      <main>
        {activeTab === 'wallet' && (
          <div>
            <BalanceCard
              balanceSats={calculateBalanceSats()}
              onOpenDeposit={() => setIsDepositOpen(true)}
              onOpenSend={() => setIsSendOpen(true)}
              onRefresh={loadInitialData}
            />

            <LedgerHistory
              invoices={invoices}
              payments={payments}
              accounts={accounts}
            />
          </div>
        )}

        {activeTab === 'ledger' && (
          <LedgerHistory
            invoices={invoices}
            payments={payments}
            accounts={accounts}
          />
        )}

        {activeTab === 'network' && (
          <NetworkDashboard />
        )}

        {activeTab === 'admin' && (
          user?.role === 'admin' ? (
            <TreasuryAdmin />
          ) : (
            <div style={{ padding: '32px', textAlign: 'center' }}>Access Denied: Admin role required.</div>
          )
        )}
      </main>

      {/* Modals */}
      <DepositModal
        isOpen={isDepositOpen}
        onClose={() => setIsDepositOpen(false)}
        onInvoiceCreated={loadInitialData}
      />

      <SendModal
        isOpen={isSendOpen}
        onClose={() => setIsSendOpen(false)}
        onPaymentComplete={loadInitialData}
      />

    </div>
  );
};

export default App;