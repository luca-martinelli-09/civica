<script lang="ts">
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	// Il link mandato alla nuova email porta qui: confermata, da adesso si accede con lei.
	let error = $state<string | null>(null);
	let done = $state(false);

	onMount(async () => {
		const token = page.url.searchParams.get('token');
		if (!token) {
			error = m.link_missing();
			return;
		}
		try {
			await api('/auth/email-change/confirmation', {
				method: 'POST',
				body: { token } satisfies Schemas['TokenRequest']
			});
			done = true;
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	});
</script>

<AuthCard
	title={error
		? m.email_change_failed()
		: done
			? m.email_change_done_title()
			: m.email_change_checking()}
>
	{#if error}
		<ErrorAlert message={error} />
	{:else if done}
		<Alert.Root>
			<CircleCheckIcon />
			<Alert.Description>{m.email_change_done()}</Alert.Description>
		</Alert.Root>
	{:else}
		<div class="flex justify-center py-4" role="status"><Spinner /></div>
	{/if}
	{#snippet footer()}
		{#if done || error}
			<Button class="w-full" href={resolve('/portale/dati')}>{m.email_change_to_data()}</Button>
			<Button variant="link" href={resolve('/login')}>{m.back_to_login()}</Button>
		{/if}
	{/snippet}
</AuthCard>
