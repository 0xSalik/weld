export interface User {
	id: number;
	name: string;
	email: string;
	is_admin: boolean;
	totp_enabled: boolean;
}

export interface SiteSettings {
	site_name: string;
	allow_signups: boolean;
	password_min_length: number;
	password_require_upper: boolean;
	password_require_lower: boolean;
	password_require_digit: boolean;
	password_require_special: boolean;
	has_custom_logo: boolean;
	logo_updated_at: string;
}

export async function req<T>(path: string, init?: RequestInit): Promise<T> {
	const res = await fetch(path, {
		credentials: 'same-origin',
		headers: { 'Content-Type': 'application/json', ...(init?.headers ?? {}) },
		...init
	});
	const data = (await res.json().catch(() => ({}))) as Record<string, unknown>;
	if (!res.ok) {
		throw new Error(typeof data.error === 'string' ? data.error : `Request failed (${res.status})`);
	}
	return data as T;
}

export const api = {
	get: <T>(path: string) => req<T>(path),
	post: <T>(path: string, body?: unknown) =>
		req<T>(path, { method: 'POST', body: body === undefined ? undefined : JSON.stringify(body) }),
	put: <T>(path: string, body?: unknown) =>
		req<T>(path, { method: 'PUT', body: body === undefined ? undefined : JSON.stringify(body) })
};

/** POST urlencoded form to a legacy form endpoint (follows redirect). */
export async function formPost(path: string, fields: Record<string, string>): Promise<void> {
	const body = new URLSearchParams(fields);
	await fetch(path, { method: 'POST', body, credentials: 'same-origin' });
}

export async function me(): Promise<User | null> {
	try {
		const r = await api.get<{ user: User }>('/api/auth/me');
		return r.user;
	} catch {
		return null;
	}
}

export function esc(s: string): string {
	return s;
}
