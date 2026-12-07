<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import InvoicesSheet from './invoices-sheet.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	type Org = Schemas['Organization'];
	const blank = (): Org => ({
		id: '',
		name: '',
		kind: '',
		tax_code: '',
		vat_number: '',
		sdi_code: '',
		pec: '',
		email: '',
		phone: '',
		address: ''
	});
	let open = $state(false);
	let form = $state<Org>(blank());
	let invoicing = $state<Org | null>(null);
	// svelte-ignore state_referenced_locally
	let q = $state(data.q);

	const fields = [
		['kind', m.orgs_kind],
		['tax_code', m.people_tax_code],
		['vat_number', m.org_vat_number],
		['sdi_code', m.orgs_sdi],
		['pec', m.orgs_pec],
		['email', m.login_email],
		['phone', m.person_phone],
		['address', m.person_street]
	] as const;

	function edit(o?: Org) {
		form = o ? { ...o } : blank();
		open = true;
	}

	const save = () =>
		form.id
			? api(`/organizations/${form.id}`, { method: 'PUT', body: form })
			: api('/organizations', { method: 'POST', body: { ...form, id: undefined } });

	function search(event: SubmitEvent) {
		event.preventDefault();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- stessa pagina, cambia solo la ricerca
		goto(`?${new URLSearchParams({ q })}`, { reset: false, replace: true });
	}
</script>

<svelte:head>
	<title>{m.nav_organizations()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.nav_organizations()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.orgs_description()}</p>
	</div>
	<Button onclick={() => edit()}>
		<PlusIcon data-icon="inline-start" />
		{m.orgs_new()}
	</Button>
</header>

<form class="relative max-w-sm" onsubmit={search}>
	<SearchIcon class="absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
	<Input class="pl-9" placeholder={m.orgs_search()} aria-label={m.orgs_search()} bind:value={q} />
</form>

{#if data.organizations.length === 0}
	<Empty.Root class="max-w-3xl rounded-2xl border bg-card">
		<Empty.Header><Empty.Title>{m.orgs_empty()}</Empty.Title></Empty.Header>
	</Empty.Root>
{:else}
	<Card.Root class="max-w-3xl">
		<Card.Content>
			<ul class="flex flex-col divide-y">
				{#each data.organizations as o (o.id)}
					<li class="flex items-center gap-3 py-3">
						<PersonAvatar person={o} />
						<div class="flex min-w-0 flex-1 flex-col">
							<a
								class="font-medium underline-offset-4 hover:underline"
								href={resolve('/(app)/organizzazioni/[id]', { id: o.id ?? '' })}>{o.name}</a
							>
							<span class="truncate text-xs text-muted-foreground">
								{[o.kind, o.tax_code, o.email, o.phone].filter(Boolean).join(' · ')}
							</span>
						</div>
						<Button variant="outline" size="sm" onclick={() => (invoicing = o)}>
							{m.orgs_invoices()}
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.org_edit({ name: o.name })}
							onclick={() => edit(o)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
{/if}

<InvoicesSheet bind:organization={invoicing} entities={data.entities} />

<FormDialog bind:open title={form.id ? form.name : m.orgs_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="org-name">{m.org_name()}</Field.FieldLabel>
			<Input id="org-name" required bind:value={form.name} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			{#each fields as [key, label] (key)}
				<Field.Field>
					<Field.FieldLabel for="org-{key}">{label()}</Field.FieldLabel>
					<Input
						id="org-{key}"
						value={form[key] ?? ''}
						oninput={(e) => (form[key] = e.currentTarget.value)}
					/>
				</Field.Field>
			{/each}
		</div>
	</Field.FieldGroup>
</FormDialog>
