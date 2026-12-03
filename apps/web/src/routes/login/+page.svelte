<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { auth } from '../../lib/stores/auth.svelte';
	import { ApiError } from '../../lib/api/types';
	import GoogleButton from '../../lib/components/GoogleButton.svelte';

	let email = $state('');
	let password = $state('');
	let error = $state<string | null>(null);
	let fieldErrors = $state<Record<string, string>>({});
	let submitting = $state(false);

	// Sudah login (refresh cookie masih valid) → tak perlu form, langsung masuk.
	$effect(() => {
		auth.init().then(() => {
			if (auth.user) goto('/dashboard', { replaceState: true });
		});
	});

	// Callback SSO Google mengarah ke sini saat gagal: ?sso=gagal&pesan=…
	$effect(() => {
		if (page.url.searchParams.get('sso') === 'gagal') {
			error = page.url.searchParams.get('pesan') ?? 'Login Google gagal, coba lagi.';
			// Bersihkan query agar pesan tidak muncul lagi saat refresh.
			goto('/login', { replaceState: true });
		}
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		error = null;
		fieldErrors = {};
		submitting = true;
		try {
			await auth.login(email.trim(), password);
			await goto('/dashboard');
		} catch (err) {
			if (err instanceof ApiError) {
				error = err.message;
				for (const d of err.details ?? []) fieldErrors[d.field] = d.issue;
			} else {
				error = 'Tidak bisa menghubungi server. Coba lagi.';
			}
		} finally {
			submitting = false;
		}
	}
</script>

<div class="mx-auto flex min-h-screen max-w-sm flex-col justify-center px-6 py-12">
	<div class="mb-8 text-center">
		<a href="/" class="inline-flex items-center gap-2.5 text-[15px] font-semibold tracking-tight">
			<svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
				<rect x="1" y="5" width="2" height="6" rx="1" fill="currentColor" />
				<rect x="4.25" y="3" width="2" height="10" rx="1" fill="currentColor" />
				<rect x="7.5" y="1" width="2" height="14" rx="1" fill="currentColor" />
				<rect x="10.75" y="4" width="2" height="8" rx="1" fill="currentColor" />
				<rect x="14" y="6" width="2" height="4" rx="1" fill="currentColor" />
			</svg>
			TranscribeAI
		</a>
		<h1 class="mt-5 text-xl font-semibold tracking-tight">Masuk ke akunmu</h1>
	</div>

	<form onsubmit={submit} class="space-y-4 rounded-(--radius-card) border border-line bg-surface p-6" novalidate>
		{#if error}
			<p role="alert" class="rounded-(--radius-control) bg-pill-negative-bg px-3 py-2 text-sm text-pill-negative-ink">
				{error}
			</p>
		{/if}

		<div>
			<label for="email" class="mb-1.5 block text-sm font-medium">Email</label>
			<input
				id="email"
				type="email"
				autocomplete="email"
				bind:value={email}
				required
				class="h-10 w-full rounded-(--radius-control) border border-control bg-surface px-3 text-sm outline-hidden placeholder:text-faint focus:border-muted"
				placeholder="nama@email.com"
			/>
			{#if fieldErrors.email}<p class="mt-1 text-xs text-danger">{fieldErrors.email}</p>{/if}
		</div>

		<div>
			<div class="mb-1.5 flex items-baseline justify-between">
				<label for="password" class="text-sm font-medium">Password</label>
				<span class="text-xs text-muted">Min. 10 karakter</span>
			</div>
			<input
				id="password"
				type="password"
				autocomplete="current-password"
				bind:value={password}
				required
				class="h-10 w-full rounded-(--radius-control) border border-control bg-surface px-3 text-sm outline-hidden focus:border-muted"
			/>
			{#if fieldErrors.password}<p class="mt-1 text-xs text-danger">{fieldErrors.password}</p>{/if}
		</div>

		<button
			type="submit"
			disabled={submitting}
			class="h-10 w-full rounded-(--radius-control) bg-accent text-sm font-medium text-white transition-colors hover:bg-accent-hover disabled:opacity-50"
		>
			{submitting ? 'Memeriksa…' : 'Masuk'}
		</button>

		<div class="flex items-center gap-3" aria-hidden="true">
			<span class="h-px flex-1 bg-line"></span>
			<span class="text-xs text-faint">atau</span>
			<span class="h-px flex-1 bg-line"></span>
		</div>
		<GoogleButton label="Masuk dengan Google" onError={(m) => (error = m)} />
	</form>

	<p class="mt-6 text-center text-sm text-muted">
		Belum punya akun?
		<a href="/register" class="font-medium text-text hover:underline">Daftar</a>
	</p>
</div>
