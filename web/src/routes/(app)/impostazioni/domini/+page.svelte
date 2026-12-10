<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import ExternalLinkIcon from '@lucide/svelte/icons/external-link';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let host = $state('');
	let pending = $state<string | null>(null);
	let error = $state<string | null>(null);

	const statusLabel: Record<string, () => string> = {
		pending: m.domain_status_pending,
		active: m.domain_status_active,
		failed: m.domain_status_failed,
		disabled: m.domain_status_disabled
	};

	async function run(key: string, action: () => Promise<void>) {
		pending = key;
		error = null;
		try {
			await action();
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			await invalidateAll();
		} finally {
			pending = null;
		}
	}

	function add(event: SubmitEvent) {
		event.preventDefault();
		run('add', async () => {
			await api('/domains', { method: 'POST', body: { host } satisfies Schemas['NewDomain'] });
			host = '';
		});
	}

	const verify = (d: string) =>
		run(d, () => api(`/domains/${encodeURIComponent(d)}/verify`, { method: 'POST' }));
	const remove = (d: string) =>
		run(d, () => api(`/domains/${encodeURIComponent(d)}`, { method: 'DELETE' }));

	const setBackoffice = (d: string, allow_backoffice: boolean) =>
		run(d, () =>
			api(`/domains/${encodeURIComponent(d)}`, {
				method: 'PATCH',
				body: { allow_backoffice } satisfies Schemas['DomainUpdate']
			})
		);

	/** Apre il dominio già autenticati: token di passaggio di 60 secondi. */
	const open = (d: string) =>
		run(d, async () => {
			const port = location.port ? `:${location.port}` : '';
			const handoff = await api<Schemas['Handoff']>('/auth/handoff', {
				method: 'POST',
				body: { host: `${d}${port}`, next: '/' } satisfies Schemas['HandoffRequest']
			});
			window.open(handoff.url, '_blank', 'noopener');
		});
	let ask = $state<Confirmation | null>(null);
</script>

<svelte:head>
	<title>{m.domains_title()} · {m.app_name()}</title>
</svelte:head>

<PageHeader title={m.domains_title()} description={m.domains_description()} />

{#if error}<ErrorAlert message={error} />{/if}

<form class="flex max-w-2xl items-end gap-2" onsubmit={add}>
	<Field.Field class="flex-1">
		<Field.FieldLabel for="host">{m.domains_add_label()}</Field.FieldLabel>
		<Input id="host" placeholder="iscrizioni.esempio.it" required bind:value={host} />
	</Field.Field>
	<Button type="submit" disabled={pending === 'add'}>
		{#if pending === 'add'}<Spinner data-icon="inline-start" />{:else}<PlusIcon
				data-icon="inline-start"
			/>{/if}
		{m.domains_add()}
	</Button>
</form>

{#if data.domains.items.length === 0}
	<Empty.Root class="rounded-2xl border bg-card">
		<Empty.Header>
			<Empty.Title>{m.domains_empty()}</Empty.Title>
			<Empty.Description>{m.domains_empty_description()}</Empty.Description>
		</Empty.Header>
	</Empty.Root>
{:else}
	<div class="flex flex-col gap-3">
		{#each data.domains.items as domain (domain.host)}
			<Card.Root>
				<Card.Header>
					<Card.Title class="flex flex-wrap items-center gap-2">
						<h2 class="break-all">{domain.host}</h2>
						<Badge variant={domain.status === 'active' ? 'default' : 'secondary'}>
							{statusLabel[domain.status]?.() ?? domain.status}
						</Badge>
						{#if domain.is_primary}<Badge variant="outline">{m.domain_primary()}</Badge>{/if}
					</Card.Title>
				</Card.Header>
				{#if domain.status === 'active'}
					<Card.Content>
						<Field.Field orientation="horizontal">
							<Field.FieldContent>
								<Field.FieldLabel for="backoffice-{domain.host}">
									{m.domains_backoffice()}
								</Field.FieldLabel>
								<Field.FieldDescription>{m.domains_backoffice_description()}</Field.FieldDescription
								>
							</Field.FieldContent>
							<Switch
								id="backoffice-{domain.host}"
								checked={domain.allow_backoffice}
								disabled={pending === domain.host}
								onCheckedChange={(v) => setBackoffice(domain.host, v)}
							/>
						</Field.Field>
					</Card.Content>
				{:else}
					<Card.Content class="flex flex-col gap-2 text-sm">
						<p>{m.domains_instructions()}</p>
						<dl
							class="grid gap-x-3 gap-y-1 rounded-md bg-muted p-3 font-mono text-xs sm:grid-cols-[auto_1fr]"
						>
							{#if data.domains.cname_target}
								<dt class="text-muted-foreground">CNAME</dt>
								<dd class="break-all">{domain.host} → {data.domains.cname_target}</dd>
							{/if}
							<dt class="text-muted-foreground">TXT</dt>
							<dd class="break-all">_verifica.{domain.host}</dd>
							<dt class="text-muted-foreground">{m.domains_value()}</dt>
							<dd class="break-all">{domain.verification_token}</dd>
						</dl>
					</Card.Content>
				{/if}
				<Card.Footer class="flex flex-wrap gap-2">
					{#if domain.status === 'active'}
						<Button
							variant="outline"
							disabled={pending === domain.host}
							onclick={() => open(domain.host)}
						>
							<ExternalLinkIcon data-icon="inline-start" />
							{m.domains_open()}
						</Button>
					{:else}
						<Button disabled={pending === domain.host} onclick={() => verify(domain.host)}>
							{#if pending === domain.host}<Spinner data-icon="inline-start" />{/if}
							{m.domains_verify()}
						</Button>
					{/if}
					<Button
						variant="ghost"
						disabled={pending === domain.host}
						onclick={() =>
							(ask = {
								title: m.domains_remove(),
								detail: domain.host,
								run: () => remove(domain.host)
							})}
					>
						{m.domains_remove()}
					</Button>
				</Card.Footer>
			</Card.Root>
		{/each}
	</div>
{/if}

<ConfirmDialog bind:confirmation={ask} />
