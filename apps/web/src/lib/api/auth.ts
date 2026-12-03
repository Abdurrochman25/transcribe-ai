import { api, setAccessToken } from './client';
import type { AuthResponse, User } from './types';

export async function register(input: {
	name: string;
	email: string;
	password: string;
	/** Wajib saat beta tertutup (BETA_INVITE_CODE aktif di server). */
	invite_code?: string;
}) {
	const body = await api<AuthResponse>('/auth/register', {
		method: 'POST',
		body: input,
		auth: false
	});
	setAccessToken(body.tokens.access_token);
	return body.user;
}

export async function login(input: { email: string; password: string }) {
	const body = await api<AuthResponse>('/auth/login', { method: 'POST', body: input, auth: false });
	setAccessToken(body.tokens.access_token);
	return body.user;
}

/** URL authorize Google (SSO) — tombol memindahkan browser ke URL ini, bukan fetch data. */
export async function googleLoginUrl(next = '/dashboard', invite?: string) {
	const q = new URLSearchParams({ next });
	if (invite) q.set('invite', invite);
	const body = await api<{ url: string }>(`/auth/google/url?${q}`, { auth: false });
	return body.url;
}

export async function logout() {
	try {
		await api<void>('/auth/logout', { method: 'POST' });
	} finally {
		setAccessToken(null);
	}
}

export async function me() {
	const body = await api<{ user: User }>('/auth/me');
	return body.user;
}
