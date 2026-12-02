<script lang="ts">
	import { page } from '$app/state';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import AuthCard from '#lib/components/auth/auth-card.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let pending = $state(false);
	// i client chiedono di solito tutto: chi accede può concedere solo la lettura
	let access = $state<'write' | 'read'>('write');
	let error = $state<string | null>(null);

	async function decide(approve: boolean) {
		pending = true;
		error = null;
		try {
			const params = Object.fromEntries(page.url.searchParams);
			const res = await api<Schemas['AuthorizeRedirect']>('/oauth/authorize', {
				method: 'POST',
				body: { ...params, approve, read_only: access === 'read' } as Schemas['AuthorizeDecision']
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
			{#if preview.scope === 'write'}
				<RadioGroup.Root bind:value={access} aria-label={m.oauth_access()} class="gap-2">
					{#each [['write', m.oauth_scope_write()], ['read', m.oauth_scope_read()]] as [value, label] (value)}
						<label class="flex items-start gap-3 rounded-md border p-3">
							<RadioGroup.Item {value} class="mt-0.5" />
							<span class="font-medium">{label}</span>
						</label>
					{/each}
				</RadioGroup.Root>
			{:else}
				<p class="font-medium">{m.oauth_scope_read()}</p>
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
