<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { leaveDevice } from '#lib/register-queue.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let error = $state<string | null>(null);

	/** Il back-office sta sul sottodominio della piattaforma: ci si arriva già autenticati. */
	async function openBackoffice() {
		error = null;
		try {
			const port = location.port ? `:${location.port}` : '';
			const handoff = await api<Schemas['Handoff']>('/auth/handoff', {
				method: 'POST',
				body: {
					host: `${data.site.backoffice_host}${port}`,
					next: '/'
				} satisfies Schemas['HandoffRequest']
			});
			location.assign(handoff.url);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	async function logout() {
		await leaveDevice(data.me);
		await api('/auth/logout', { method: 'POST' });
		await invalidateAll();
	}
</script>

<AuthCard
	title={data.site.name}
	description={data.me
		? m.landing_signed_in({ name: data.me.first_name })
		: m.landing_description()}
>
	{#if error}<ErrorAlert message={error} />{/if}
	<p class="text-sm text-muted-foreground">{m.landing_soon()}</p>
	{#snippet footer()}
		{#if data.me}
			<Button class="w-full" onclick={openBackoffice}>
				<ExternalLinkIcon data-icon="inline-start" />
				{m.landing_backoffice()}
			</Button>
			<Button variant="link" onclick={logout}>{m.logout()}</Button>
		{:else}
			<Button class="w-full" href={resolve('/login')}>{m.login_submit()}</Button>
		{/if}
	{/snippet}
</AuthCard>
