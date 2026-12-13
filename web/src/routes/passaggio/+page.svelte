<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { localPath } from '#lib/local-path.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	// Passaggio da un altro dominio dell'ente: si entra solo dopo aver visto con quale account,
	// così un collegamento mandato da altri non apre la loro sessione a nostra insaputa.
	// Il token sta dopo `#`, che il browser non manda al server.
	const token = new URLSearchParams(page.url.hash.slice(1)).get('token');
	const next = localPath(page.url.searchParams.get('next'), page.url.origin);
	let email = $state<string | null>(null);
	let error = $state<string | null>(token ? null : m.link_missing());
	let busy = $state(false);

	const failed = (e: unknown) => (error = e instanceof ApiError ? e.message : m.error_internal());

	onMount(async () => {
		if (!token) return;
		try {
			const account = await api<Schemas['HandoffAccount']>('/auth/handoff/checks', {
				method: 'POST',
				body: { token } satisfies Schemas['TokenRequest']
			});
			email = account.email;
		} catch (e) {
			failed(e);
		}
	});

	async function confirm() {
		if (!token) return;
		busy = true;
		try {
			await api('/auth/handoff/redemption', {
				method: 'POST',
				body: { token } satisfies Schemas['TokenRequest']
			});
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- percorso locale controllato da localPath
			await goto(next ?? resolve('/(app)'), { replace: true });
		} catch (e) {
			failed(e);
		} finally {
			busy = false;
		}
	}
</script>

<AuthCard
	title={error ? m.magic_failed() : m.handoff_title()}
	description={email && !error ? m.handoff_account({ email }) : undefined}
>
	{#if error}
		<ErrorAlert message={error} />
	{:else if !email}
		<div class="flex justify-center py-4" role="status"><Spinner /></div>
	{/if}
	{#snippet footer()}
		{#if error}
			<Button variant="link" href={resolve('/login')}>{m.back_to_login()}</Button>
		{:else if email}
			<Button class="w-full" disabled={busy} onclick={confirm}>{m.handoff_confirm()}</Button>
		{/if}
	{/snippet}
</AuthCard>
