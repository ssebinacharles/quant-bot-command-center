/** Snail AI Rust-native API adapter. Token intentionally stays in memory only. */
import axios from 'axios';

const API_BASE_URL = import.meta.env.VITE_API_BASE_URL || '/api/alpha';
let accessToken = null;

const api = axios.create({
  baseURL: API_BASE_URL,
  timeout: 8000,
  headers: { Accept: 'application/json' },
});
api.interceptors.request.use((config) => {
  if (accessToken) config.headers.Authorization = `Bearer ${accessToken}`;
  return config;
});

export async function fetchTradeLogs({ signal } = {}) {
  return (await api.get('/trades/', { signal })).data;
}
export async function fetchMarketStates({ signal } = {}) {
  return (await api.get('/market-states/', { signal })).data;
}
export async function fetchAnalytics({ signal } = {}) {
  return (await api.get('/dashboard/analytics/', { signal })).data;
}
export async function fetchBacktestRuns({ signal } = {}) {
  return (await api.get('/backtest-runs/', { signal })).data;
}
export async function fetchAIHealth({ signal } = {}) {
  return (await api.get('/ai/status/', { signal })).data;
}
export async function fetchReadiness({ signal } = {}) {
  return (await axios.get('/health/ready', { signal, timeout: 8000 })).data;
}
export function getApiErrorMessage(error) {
  return error?.response?.data?.detail || error?.response?.data?.error || error?.message || 'The request failed.';
}
export async function fetchAgents({ signal } = {}) {
  return (await api.get('/agents/status/', { signal })).data;
}
export async function fetchCommandOverview({ signal, symbol } = {}) {
  return (await api.get('/command/overview/', { signal, params: symbol ? { symbol } : {} })).data;
}
export async function fetchPlaybooks({ signal } = {}) {
  return (await api.get('/playbooks/', { signal })).data;
}
export async function fetchDecisions({ signal } = {}) {
  return (await api.get('/decisions/', { signal })).data;
}
export async function initCsrf() {
  // Bearer auth is used instead of Django cookies; there is no CSRF handshake.
  return { mode: 'bearer' };
}
export async function loginSession(username, password) {
  const res = await axios.post('/api/auth/login/', { username, password }, { timeout: 8000 });
  if (!res.data?.token) throw new Error('No authentication token was issued.');
  accessToken = res.data.token;
  return { username: res.data.username, expires_at: res.data.expires_at };
}
export async function logoutSession() {
  try {
    if (accessToken) await axios.post('/api/auth/logout/', {}, {
      headers: { Authorization: `Bearer ${accessToken}` }, timeout: 8000,
    });
  } finally {
    accessToken = null;
  }
}

// Admin-only, explicitly enabled PAPER simulator; no MT5 broker orders.
export async function fetchPaperStatus() {
  return (await api.get('/paper/status/')).data;
}
export async function setupPaperAccount(data) {
  return (await api.post('/paper/setup/', data)).data;
}
export async function configurePaperSymbol(spec) {
  return (await api.post('/paper/symbols/', spec)).data;
}
export async function enablePaperSimulation(enabled) {
  return (await api.post('/paper/enable/', { enabled })).data;
}

export async function operationRead(path, signal) {
  return (await api.get(path, { signal })).data;
}
export async function operationWrite(path, body) {
  return (await api.post(path, body, { timeout: 15000 })).data;
}
