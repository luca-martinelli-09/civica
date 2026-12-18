<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { reload } from '#lib/reload.js';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import type { FilterField } from '#lib/filters.js';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import { kindName } from '#lib/notices.js';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import KindsCard from './kinds-card.svelte';
	import PublicPageDialog from './public-page-dialog.svelte';
	import GlobeIcon from '@lucide/svelte/icons/globe';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const byKind = $derived(
		data.kinds
			.map(({ code }) => ({ kind: code, notices: data.notices.filter((n) => n.kind === code) }))
			.filter((g) => g.notices.length > 0)
	);

	const entityField: FilterField = $derived({
		key: 'entita',
		label: m.ms_entity(),
		icon: Building2Icon,
		kind: 'select',
		fixed: true,
		options: data.entities.map((e) => ({ value: e.id, label: e.name })),
		default: [data.entity]
	});

	let error = $state<string | null>(null);
	let pageKind = $state<string | null>(null);
	const pageOf = (kind: string) => data.pages.find((p) => p.kind === kind);

	const open = (n: Schemas['Notice']) =>
		resolve('/(app)/impostazioni/informative/[id]', { id: n.id });
	const create = resolve('/(app)/impostazioni/informative/nuova');

	let confirmation = $state<Confirmation | null>(null);
	const publication = (n: Schemas['Notice'], accept: boolean) =>
		api(`/notices/${n.id}/publication${accept ? '?accept_emails=true' : ''}`, { method: 'POST' });

	// un testo con email che non sono dell'ente si pubblica solo dopo averle viste
	async function publish(n: Schemas['Notice']) {
		error = null;
		try {
			await publication(n, false);
			await reload();
		} catch (e) {
			if (e instanceof ApiError && e.code === 'notice.foreign_email') {
				confirmation = {
					title: m.notices_foreign_email_title(),
					detail: m.notices_foreign_email_detail({ emails: e.detail ?? '' }),
					run: () => publication(n, true).then(reload)
				};
			} else error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	type N = Schemas['Notice'];
	const columns: Column<N>[] = [
		{ label: m.notices_title_label(), cell: titleCell, primary: true },
		{ label: m.notices_version_label(), cell: versionCell },
		{ label: m.notices_locale(), cell: localeCell, from: 'lg' },
		{ label: m.set_col_status(), cell: statusCell, end: true }
	];
	const archived = (n: N) => !!data.kinds.find((k) => k.code === n.kind)?.archived;
	const actions = (n: N) =>
		!n.published_at
			? [
					{ label: m.edit(), href: open(n) },
					{ label: m.notices_publish(), onselect: () => publish(n) }
				]
			: !n.retired_at && !archived(n)
				? [{ label: m.notices_new_version(), href: `${create}?da=${n.id}` }]
				: [];
</script>

{#snippet titleCell(n: N)}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<a class="font-medium underline-offset-4 hover:underline" href={open(n)}>{n.title}</a>
{/snippet}
{#snippet versionCell(n: N)}{n.version}{/snippet}
{#snippet localeCell(n: N)}{n.locale}{/snippet}
{#snippet statusCell(n: N)}
	{#if n.retired_at}
		<span class="text-xs text-muted-foreground"
			>{m.notices_retired({ date: date(n.retired_at) })}</span
		>
	{:else if n.published_at}
		<Badge variant="secondary">{m.notices_published({ date: date(n.published_at) })}</Badge>
	{:else}
		<Badge>{m.notices_draft()}</Badge>
	{/if}
{/snippet}
{#snippet menu(n: N)}
	<RowMenu
		name={n.title}
		actions={actions(n)}
		remove={n.published_at
			? undefined
			: { run: () => api(`/notices/${n.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<svelte:head><title>{m.notices_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.notices_title()} description={m.notices_description()}>
	{#if data.entity}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<Button href={`${create}?entita=${data.entity}`}>
			<PlusIcon data-icon="inline-start" />
			{m.notices_new()}
		</Button>
	{/if}
</PageHeader>

<div class="flex flex-col gap-4">
	{#if data.entities.length > 1}<FilterBar fields={[entityField]} search={false} />{/if}
	{#if error}<ErrorAlert message={error} />{/if}
	<KindsCard kinds={data.kinds} />

	{#each byKind as g (g.kind)}
		<PageSection bare title={kindName(data.kinds, g.kind)}>
			{#snippet description()}
				{@const page = pageOf(g.kind)}
				{#if page}
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
					<a
						class="underline-offset-4 hover:underline"
						href={resolve('/informative/[slug]', { slug: page.slug })}
						target="_blank">{m.notices_public_at({ path: `/informative/${page.slug}` })}</a
					>
				{/if}
			{/snippet}
			{#snippet action()}
				<Button size="sm" variant="outline" onclick={() => (pageKind = g.kind)}>
					<GlobeIcon data-icon="inline-start" />
					{m.notices_public_page()}
				</Button>
			{/snippet}
			<DataTable
				rows={g.notices}
				key={(n) => n.id}
				name={(n) => n.title}
				label={kindName(data.kinds, g.kind)}
				{columns}
				{menu}
				href={open}
				muted={(n) => !!n.retired_at}
			/>
		</PageSection>
	{:else}
		<EmptyState title={m.notices_empty()} />
	{/each}
</div>

{#if pageKind}
	<PublicPageDialog
		entity={data.entity}
		kind={pageKind}
		name={kindName(data.kinds, pageKind)}
		slug={pageOf(pageKind)?.slug ?? null}
		position={pageOf(pageKind)?.position ?? 0}
		onclose={() => (pageKind = null)}
	/>
{/if}

<ConfirmDialog bind:confirmation />
