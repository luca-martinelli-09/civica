<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { clearFilters, filtering, type FilterField } from '#lib/filters.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import RecoveryDialog from './recovery-dialog.svelte';
	import { tenantStatuses } from './tenant-status.js';
	import type { PageProps } from './$types';

	/** Gli enti della piattaforma: ricerca, stato, ordine, pagine e le azioni di ognuno. */
	let { data }: PageProps = $props();

	type Row = Schemas['PlatformTenant'];
	const fields = $derived<FilterField[]>([
		{
			key: 'stato',
			label: m.console_status(),
			icon: CircleDotIcon,
			kind: 'select',
			options: Object.values(tenantStatuses).map((s) => ({ value: s.param, label: s.label() }))
		}
	]);
	const href = (t: Row) => resolve('/console/(area)/enti/[id]', { id: t.id });

	let error = $state<string | null>(null);
	let confirmation = $state<Confirmation | null>(null);
	let recoveryFor = $state<Row | null>(null);

	async function act(t: Row, path: string, done: string, body?: unknown) {
		error = null;
		try {
			await api(`/platform/tenants/${t.id}${path}`, { method: 'POST', body });
			toast(done);
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const archive = (t: Row) =>
		(confirmation = {
			title: m.console_archive_title({ name: t.name }),
			detail: m.console_archive_hint(),
			run: async () => {
				await api(`/platform/tenants/${t.id}/archive`, { method: 'POST' });
				await invalidateAll();
			}
		});
</script>

<svelte:head><title>{m.console_nav_tenants()} · {m.console_title()}</title></svelte:head>

{#snippet nameCell(t: Row)}
	<!-- il link apre la riga anche da tastiera; il clic sulla riga è una scorciatoia -->
	<a class="block font-medium underline-offset-4 hover:underline" href={href(t)}>{t.name}</a>
	<span class="block text-xs text-muted-foreground">{t.slug}</span>
{/snippet}
{#snippet createdCell(t: Row)}<span class="tabular-nums">{date(t.created_at)}</span>{/snippet}
{#snippet statusCell(t: Row)}
	{@const s = tenantStatuses[t.status]}
	<Chip tone={s?.tone ?? 'muted'}>{s?.label() ?? t.status}</Chip>
	{#if t.archive_expired}<Chip tone="danger">{m.console_to_delete()}</Chip>{/if}
{/snippet}
{#snippet rowMenu(t: Row)}
	<RowMenu
		name={t.name}
		actions={[
			{ label: m.console_open(), href: href(t) },
			{
				label: m.console_edit(),
				href: resolve('/console/(area)/enti/[id]/modifica', { id: t.id })
			},
			...(t.status === 'archived'
				? t.archive_expired
					? []
					: [
							{
								label: m.console_restore(),
								onselect: () => act(t, '/restoration', m.console_restored())
							}
						]
				: [
						t.status === 'active'
							? {
									label: m.console_deactivate(),
									onselect: () => act(t, '/status', m.console_deactivated(), { status: 'inactive' })
								}
							: {
									label: m.console_activate(),
									onselect: () => act(t, '/status', m.console_activated(), { status: 'active' })
								},
						{ label: m.arec_open(), onselect: () => (recoveryFor = t) },
						{ label: m.console_archive(), onselect: () => archive(t) }
					])
		]}
	/>
{/snippet}
{#snippet newTenant(variant: 'default' | 'outline' = 'default')}
	<Button {variant} href={resolve('/console/(area)/enti/nuovo')}>
		<PlusIcon data-icon="inline-start" />
		{m.console_new_tenant()}
	</Button>
{/snippet}
<!-- nel vuoto lo stesso pulsante, secondario: il primario è già in testata -->
{#snippet emptyAction()}{@render newTenant('outline')}{/snippet}

<PageHeader
	title={m.console_nav_tenants()}
	count={data.tenants.total}
	description={m.console_tenants_description()}
>
	{@render newTenant()}
</PageHeader>

<FilterBar {fields} searchLabel={m.console_search()} />
{#if error}<ErrorAlert message={error} />{/if}
<DataTable
	rows={data.tenants.items}
	key={(t) => t.id}
	label={m.console_nav_tenants()}
	name={(t) => t.name}
	{href}
	menu={rowMenu}
	muted={(t) => t.status === 'archived'}
	defaultSort="-creato"
	columns={[
		{ label: m.console_tenant(), cell: nameCell, primary: true, sort: 'nome' },
		{ label: m.console_created(), cell: createdCell, sort: 'creato', from: 'lg' },
		{ label: m.console_status(), cell: statusCell, end: true }
	] satisfies Column<Row>[]}
	empty={{ title: m.console_tenants_empty(), action: emptyAction }}
	filtered={filtering(page.url.searchParams, fields, ['cerca'])}
	onclear={() => clearFilters(fields, ['cerca'])}
/>
<Pagination total={data.tenants.total} perPage={data.tenants.per_page} />

<ConfirmDialog bind:confirmation />
<RecoveryDialog bind:tenant={recoveryFor} />
