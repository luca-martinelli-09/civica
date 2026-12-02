<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Chiavi dell'API pubblica per le integrazioni esterne. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);
	let token = $state<string | null>(null);
	const when = (d: string) =>
		new Date(d).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
	const scopes: [string, () => string][] = [
		['enrollments.read', m.apikey_scope_enrollments],
		['offers.read', m.apikey_scope_offers]
	];
	const scopeLabel = (s: string) => scopes.find(([k]) => k === s)?.[1]() ?? s;

	let open = $state(false);
	let form = $state({ name: '', scopes: ['enrollments.read'] as string[] });
	async function create() {
		const created = await api<Schemas['CreatedApiKey']>('/api-keys', {
			method: 'POST',
			body: { name: form.name, scopes: form.scopes } satisfies Schemas['ApiKeyInput']
		});
		token = created.token;
	}
	async function revoke(id: string) {
		error = null;
		try {
			await api(`/api-keys/${id}/revoke`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<svelte:head><title>{m.apikey_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.apikey_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.apikey_description()}</p>
	</div>
	<div class="flex flex-wrap gap-2">
		<Button variant="outline" href="/api/docs" target="_blank">
			<ExternalLinkIcon data-icon="inline-start" />
			{m.apikey_docs()}
		</Button>
		<Button onclick={() => ((form = { name: '', scopes: ['enrollments.read'] }), (open = true))}>
			<PlusIcon data-icon="inline-start" />
			{m.apikey_new()}
		</Button>
	</div>
</header>

{#if error}<ErrorAlert message={error} />{/if}
{#if token}
	<Alert.Root>
		<Alert.Title>{m.apikey_token_title()}</Alert.Title>
		<Alert.Description>
			<p>{m.apikey_token_hint()}</p>
			<code class="mt-1 block font-mono text-xs break-all">{token}</code>
			<code class="mt-2 block font-mono text-xs break-all text-muted-foreground"
				>curl -H "Authorization: Bearer {token.slice(0, 12)}…" {location.origin}/api/v1/enrollments</code
			>
		</Alert.Description>
	</Alert.Root>
{/if}

<Card.Root>
	<Card.Content>
		{#if data.keys.length === 0}
			<p class="text-sm text-muted-foreground">{m.apikey_none()}</p>
		{:else}
			<ul class="flex flex-col divide-y">
				{#each data.keys as k (k.id)}
					<li class="flex flex-wrap items-center gap-2 py-3 text-sm">
						<span class="flex-1">
							<span class="block font-medium">{k.name}</span>
							<span class="font-mono text-xs text-muted-foreground">{k.prefix}…</span>
							<span class="text-muted-foreground">
								· {k.last_used_at
									? m.apikey_used({ when: when(k.last_used_at) })
									: m.apikey_never_used()}
							</span>
						</span>
						{#each k.scopes as s (s)}<Badge variant="outline">{scopeLabel(s)}</Badge>{/each}
						{#if k.revoked_at}
							<Badge variant="destructive">{m.apikey_revoked()}</Badge>
						{:else}
							<Button size="sm" variant="ghost" onclick={() => revoke(k.id)}
								>{m.apikey_revoke()}</Button
							>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>

<FormDialog bind:open title={m.apikey_new()} description={m.apikey_new_hint()} onsubmit={create}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="ak-name">{m.apikey_name()}</Field.FieldLabel>
			<Input id="ak-name" required bind:value={form.name} />
		</Field.Field>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.apikey_scopes()}</Field.FieldLegend>
			{#each scopes as [code, label] (code)}
				<label class="flex min-h-11 items-center gap-3 text-sm">
					<Checkbox
						checked={form.scopes.includes(code)}
						onCheckedChange={(on) =>
							(form.scopes = on ? [...form.scopes, code] : form.scopes.filter((s) => s !== code))}
					/>
					{label()}
				</label>
			{/each}
		</Field.FieldSet>
	</Field.FieldGroup>
</FormDialog>
