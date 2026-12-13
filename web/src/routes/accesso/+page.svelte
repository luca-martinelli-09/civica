<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	// Il link dell'email porta qui: il token si usa una volta sola, poi si entra.
	let error = $state<string | null>(null);

	onMount(async () => {
		const token = page.url.searchParams.get('token');
		if (!token) {
			error = m.link_missing();
			return;
		}
		try {
			const second = await api<Schemas['SecondStep'] | undefined>('/auth/magic-link/confirmation', {
				method: 'POST',
				body: { token } satisfies Schemas['TokenRequest']
			});
			// con la verifica in due passaggi il link non basta: il codice si chiede nella pagina di accesso
			if (second) {
				const login = `${resolve('/login')}?challenge=${encodeURIComponent(second.challenge)}`;
				// eslint-disable-next-line svelte/no-navigation-without-resolve -- percorso risolto qui sopra, con la sfida
				await goto(login, { replace: true });
			} else await goto(resolve('/(app)'), { replace: true });
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	});
</script>

<AuthCard title={error ? m.magic_failed() : m.magic_checking()}>
	{#if error}
		<ErrorAlert message={error} />
	{:else}
		<div class="flex justify-center py-4" role="status"><Spinner /></div>
	{/if}
	{#snippet footer()}
		{#if error}
			<Button class="w-full" href={resolve('/link-di-accesso')}>{m.email_request_send()}</Button>
			<Button variant="link" href={resolve('/login')}>{m.back_to_login()}</Button>
		{/if}
	{/snippet}
</AuthCard>
