/**
 * Security headers untuk semua respons web — docs/08 §3.
 * CSP TIDAK lagi di-set di sini: kit merawatnya via `kit.csp` (vite.config.ts)
 * supaya nonce/hash disuntikkan ke script inline hydration-nya sendiri —
 * header manual `script-src 'self'` memblokir script itu sehingga router
 * client-side (navigasi/goto) tidak berfungsi.
 * HSTS ditangani proxy/TLS di depan (Caddy/Cloudflare — docs/11 runbook).
 *
 * Catatan template: `import type { Handle } from '@sveltejs/kit'` tidak bisa
 * dipakai — kit 3.1.1 tidak mengekspor `./types` sehingga deklarasi ambient
 * gagal dimuat svelte-check (pola workaround yang sama dengan $lib). Tipe
 * struktural lokal di bawah ekuivalen untuk hook yang hanya mem-pass event.
 */
type HandleHook = (input: {
	// eslint-disable-next-line @typescript-eslint/no-explicit-any
	event: any;
	// eslint-disable-next-line @typescript-eslint/no-explicit-any
	resolve: (event: any, opts?: any) => Promise<Response>;
}) => Promise<Response>;

export const handle: HandleHook = async ({ event, resolve }) => {
	const response = await resolve(event);

	response.headers.set('X-Content-Type-Options', 'nosniff');
	response.headers.set('X-Frame-Options', 'DENY');
	response.headers.set('Referrer-Policy', 'strict-origin-when-cross-origin');

	return response;
};
