<script lang="ts">
	import { page } from '$app/state';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import AreaLevels from '#lib/components/app/area-levels.svelte';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Level } from '#lib/oauth-areas.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let pending = $state(false);
	// un livello per area; si parte da quanto chiede il client (di solito tutto)
	const most = (): Level => (data.preview?.scope === 'write' ? 'write' : 'read');
	const all = (level: Level) =>
		Object.fromEntries((data.preview?.areas ?? []).map((a) => [a, level])) as Record<string, Level>;
	let levels = $state(all(most()));
	let error = $state<string | null>(null);

	async function decide(approve: boolean) {
		pending = true;
		error = null;
		try {
			const params = Object.fromEntries(page.url.searchParams);
			const res = await api<Schemas['AuthorizeRedirect']>('/oauth/authorize', {
				method: 'POST',
				body: { ...params, approve, levels } as unknown as Schemas['AuthorizeDecision']
			});
			// si torna al client, su un altro sito o sul suo computer
			window.location.assign(res.redirect_to);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			pending = false;
		}
	}
</script>

{#if data.preview}
	{@const preview = data.preview}
	<AuthCard
		title={m.oauth_title({ client: preview.client_name })}
		description={m.oauth_description({ client: preview.client_name })}
	>
		<div class="flex flex-col gap-3 text-sm">
			{#if error}<ErrorAlert message={error} />{/if}
			<div class="flex flex-wrap items-center justify-between gap-2">
				<span class="font-medium">{m.oauth_areas()}</span>
				<span class="flex gap-1">
					<Button size="sm" variant="outline" onclick={() => (levels = all('read'))}>
						{m.oauth_preset_read()}
					</Button>
					{#if preview.scope === 'write'}
						<Button size="sm" variant="outline" onclick={() => (levels = all('write'))}>
							{m.oauth_preset_all()}
						</Button>
					{/if}
				</span>
			</div>
			<AreaLevels areas={preview.areas} bind:levels canWrite={preview.scope === 'write'} />
			{#if preview.scope !== 'write'}
				<p class="text-muted-foreground">{m.oauth_write_not_asked()}</p>
			{/if}
			<p class="text-muted-foreground">{m.oauth_excluded()}</p>
			<p class="text-muted-foreground">{m.oauth_return({ host: preview.redirect_host })}</p>
			<p class="text-muted-foreground">{m.oauth_revoke_hint()}</p>
		</div>
		{#snippet footer()}
			<Button class="w-full" disabled={pending} onclick={() => decide(true)}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.oauth_approve()}
			</Button>
			<Button variant="outline" class="w-full" disabled={pending} onclick={() => decide(false)}>
				{m.oauth_deny()}
			</Button>
		{/snippet}
	</AuthCard>
{:else}
	<AuthCard title={m.oauth_invalid_title()}>
		<ErrorAlert message={data.error ?? m.error_internal()} />
	</AuthCard>
{/if}
