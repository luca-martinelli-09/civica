<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import SearchIcon from '@lucide/svelte/icons/search';
	import PersonAvatar from '#lib/components/app/person-avatar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	// svelte-ignore state_referenced_locally
	let q = $state(data.q);

	function search(event: SubmitEvent) {
		event.preventDefault();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- stessa pagina, cambia solo la ricerca
		goto(`?${new URLSearchParams({ q })}`, { reset: false, replace: true });
	}
</script>

<svelte:head>
	<title>{m.nav_organizations()} · {m.app_name()}</title>
</svelte:head>

<PageHeader
	title={m.nav_organizations()}
	count={data.organizations.length}
	description={m.orgs_description()}
/>

<div class="flex flex-wrap items-center justify-between gap-2">
	<form class="relative w-full max-w-sm" onsubmit={search}>
		<SearchIcon
			class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
		/>
		<Input
			type="search"
			class="h-9 bg-card pl-9"
			placeholder={m.orgs_search()}
			aria-label={m.orgs_search()}
			bind:value={q}
		/>
	</form>
	<Button size="sm" href={resolve('/(app)/organizzazioni/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.orgs_new()}
	</Button>
</div>

{#if data.organizations.length === 0}
	<Empty.Root class="rounded-xl border bg-card">
		<Empty.Header><Empty.Title>{m.orgs_empty()}</Empty.Title></Empty.Header>
		<Empty.Content>
			<Button size="sm" href={resolve('/(app)/organizzazioni/nuova')}>
				<PlusIcon data-icon="inline-start" />
				{m.orgs_new()}
			</Button>
		</Empty.Content>
	</Empty.Root>
{:else}
	<Card.Root class="py-0">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.org_name()}</Table.Head>
					<Table.Head>{m.orgs_kind()}</Table.Head>
					<Table.Head class="hidden md:table-cell">{m.people_tax_code()}</Table.Head>
					<Table.Head>{m.people_contacts()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each data.organizations as o (o.id)}
					<Table.Row>
						<Table.Cell>
							<span class="flex items-center gap-2">
								<PersonAvatar person={o} size={24} />
								<a
									class="font-semibold underline-offset-4 hover:underline"
									href={resolve('/(app)/organizzazioni/[id]', { id: o.id ?? '' })}>{o.name}</a
								>
							</span>
						</Table.Cell>
						<Table.Cell>{o.kind ?? ''}</Table.Cell>
						<Table.Cell class="hidden font-mono text-xs md:table-cell">
							{o.tax_code || o.vat_number || ''}
						</Table.Cell>
						<Table.Cell class="text-muted-foreground">
							{[o.email, o.phone].filter(Boolean).join(' · ')}
						</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	</Card.Root>
{/if}
