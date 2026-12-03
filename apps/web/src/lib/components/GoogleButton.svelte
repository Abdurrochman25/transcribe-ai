<script lang="ts">
	/**
	 * Tombol SSO Google — achromatic ledger: mark "G" satu warna tinta
	 * (tanpa warna merek), kontrol tint ber-border seperti input form.
	 * Klik → ambil URL authorize dari API → navigasi penuh ke Google.
	 */
	import { googleLoginUrl } from '../api/auth';
	import { ApiError } from '../api/types';

	let {
		next = '/dashboard',
		label = 'Lanjutkan dengan Google',
		/** Kode undangan beta — dipakai server saat membuat akun baru. */
		invite,
		onError
	}: {
		next?: string;
		label?: string;
		invite?: string;
		onError?: (pesan: string) => void;
	} = $props();

	let busy = $state(false);

	async function start() {
		if (busy) return;
		busy = true;
		try {
			// Navigasi penuh (bukan goto SPA): kembali via callback API yang
			// men-set cookie refresh, lalu web memulihkan sesi via /auth/refresh.
			window.location.assign(await googleLoginUrl(next, invite));
		} catch (err) {
			busy = false;
			onError?.(
				err instanceof ApiError ? err.message : 'Tidak bisa menghubungi server. Coba lagi.'
			);
		}
	}
</script>

<button
	type="button"
	onclick={start}
	disabled={busy}
	class="inline-flex h-10 w-full items-center justify-center gap-2.5 rounded-(--radius-control) border border-control bg-surface text-sm font-medium text-text transition-colors hover:bg-surface-2 disabled:opacity-50"
>
	<svg width="15" height="15" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
		<path
			d="M12.48 10.92v3.28h7.84c-.24 1.84-.853 3.187-1.787 4.133-1.147 1.147-2.933 2.4-6.053 2.4-4.827 0-8.6-3.893-8.6-8.72s3.773-8.72 8.6-8.72c2.6 0 4.507 1.027 5.907 2.347l2.307-2.307C18.747 1.44 16.133 0 12.48 0 5.867 0 .307 5.387.307 12s5.56 12 12.173 12c3.573 0 6.267-1.173 8.373-3.36 2.16-2.16 2.84-5.213 2.84-7.667 0-.76-.053-1.467-.173-2.053H12.48z"
		/>
	</svg>
	<span>{busy ? 'Mengalihkan…' : label}</span>
</button>
