import { writable } from 'svelte/store';
import type { SiteSettings, User } from './api';

export const currentUser = writable<User | null>(null);
export const siteSettings = writable<SiteSettings | null>(null);
export const paletteOpen = writable(false);
export const toasts = writable<{ id: number; message: string }[]>([]);

let toastSeq = 0;
export function toast(message: string) {
	const id = ++toastSeq;
	toasts.update((t) => [...t, { id, message }]);
	setTimeout(() => toasts.update((t) => t.filter((x) => x.id !== id)), 4200);
}

export function readFlash() {
	const m = document.cookie.match(/weld_flash=([^;]+)/);
	if (!m) return;
	document.cookie = 'weld_flash=; path=/; max-age=0';
	try {
		toast(decodeURIComponent(m[1].replace(/\+/g, ' ')));
	} catch {
		toast(m[1]);
	}
}
