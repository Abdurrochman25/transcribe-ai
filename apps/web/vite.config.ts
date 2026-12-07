import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

// Origin API versi browser — PUBLIC_API_URL di-bake Vite saat build
// (build arg compose / Dockerfile.web). Sumber yang sama dengan hooks.server.ts.
type CspHostSource = `${string}://${string}.${string}` | `${string}://localhost`;
const apiOrigin: CspHostSource = (() => {
	const url = process.env.PUBLIC_API_URL ?? 'http://localhost:8080/api/v1';
	try {
		return new URL(url).origin as CspHostSource;
	} catch {
		return 'http://localhost:8080' as CspHostSource;
	}
})();

export default defineConfig({
	// SvelteKit memuat env untuk $env/* sendiri (prefix PUBLIC_), tapi
	// import.meta.env tetap pakai envPrefix default Vite ('VITE_') —
	// PUBLIC_API_URL di client.ts tidak pernah ter-replace tanpa ini.
	// Vite memprioritaskan process.env (build arg Docker) di atas .env.
	envPrefix: ['VITE_', 'PUBLIC_'],
	plugins: [
		tailwindcss(),
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			// Deploy sebagai Node server (Docker/VPS) — lihat docs/09-deployment.md
			adapter: adapter(),
			// CSP WAJIB dikonfigurasi di sini (bukan header manual di hooks.server.ts):
			// kit menyuntikkan nonce/hash ke script inline hydration-nya sendiri.
			// `script-src 'self'` polos dari header manual memblokir script itu
			// → router client-side tidak hidup → navigasi/goto gagal. docs/08 §3.
			csp: {
				// Nonce untuk halaman dinamis, hash bila nanti ada prerender.
				mode: 'auto',
				directives: {
					'default-src': ['self'],
					'script-src': ['self'],
					// Svelte scoped style + Tailwind: stylesheet eksternal + inline kecil.
					'style-src': ['self', 'unsafe-inline'],
					'img-src': ['self', 'data:'],
					// fetch/XHR/SSE ke API.
					'connect-src': ['self', apiOrigin],
					// elemen <audio> streaming dari API.
					'media-src': ['self', apiOrigin, 'blob:'],
					'font-src': ['self', 'data:'],
					'object-src': ['none'],
					'base-uri': ['self'],
					'form-action': ['self'],
					'frame-ancestors': ['none']
				}
			}
		})
	]
});
