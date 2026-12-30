export function getToken() {
  return localStorage.getItem('pwnpi_token') || '';
}

export function setToken(t) {
  if (t) localStorage.setItem('pwnpi_token', t);
  else localStorage.removeItem('pwnpi_token');
}

export async function api(path, opts = {}) {
  const token = getToken();
  const headers = { 'Content-Type': 'application/json', ...(opts.headers || {}) };
  if (token) headers.Authorization = 'Bearer ' + token;

  const res = await fetch(path, { ...opts, headers });
  if (res.status === 401) {
    setToken('');
    const err = new Error('unauthorized');
    err.status = 401;
    throw err;
  }
  if (res.status === 204) return null;
  const data = await res.json();
  if (!res.ok) throw new Error(data.error || res.statusText);
  return data;
}
