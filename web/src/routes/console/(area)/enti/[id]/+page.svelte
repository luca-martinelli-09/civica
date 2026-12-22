<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import DownloadIcon from '@lucide/svelte/icons/download';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { api, ApiError } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { date, dateTime, number } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import ActionFeed from '../../action-feed.svelte';
	import { legalForms } from '../../legal-forms.js';
	import RecoveryDialog from '../../recovery-dialog.svelte';
	import { tenantStatuses } from '../../tenant-status.js';
	import type { PageProps } from './$types';

	/** La scheda di un ente: dati, numeri, amministratori, archiviazione e azioni degli operatori. */
	let { data }: PageProps = $props();
	const t = $derived(data.tenant);
	const status = $derived(tenantStatuses[t.status]);
	const archived = $derived(t.status === 'archived');
	const DAY = 86_400_000;
	const restoreUntil = $derived(
		t.archived_at ? new Date(new Date(t.archived_at).getTime() + 30 * DAY) : null
	);

	let error = $state<string | null>(null);
	let confirmation = $state<Confirmation | null>(null);
	let recoveryFor = $state<{ id: string; name: string } | null>(null);
	let deleting = $state(false);
	let confirmSlug = $state('');
	let exporting = $state(false);

	const act = (action: string, path: string, done: string, body?: unknown) =>
		(confirmation = {
			title: action,
			detail: t.name,
			action,
			done,
			run: async () => {
				await api(`/platform/tenants/${t.id}${path}`, { method: 'POST', body });
				await invalidateAll();
			}
		});
	async function prepareExport() {
		exporting = true;
		error = null;
		try {
			await api(`/platform/tenants/${t.id}/export`, { method: 'POST' });
			toast(m.console_export_ready());
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
		exporting = false;
	}
	const archive = () =>
		(confirmation = {
			title: m.console_archive_title({ name: t.name }),
			detail: m.console_archive_hint(),
			run: async () => {
				await api(`/platform/tenants/${t.id}/archive`, { method: 'POST' });
				await invalidateAll();
			}
		});
	const legalForm = $derived(legalForms.find(([v]) => v === t.legal_form)?.[1]() ?? t.legal_form);
	const exportUrl = $derived(`/api/platform/tenants/${t.id}/export`);
</script>

<svelte:head><title>{t.name} · {m.console_title()}</title></svelte:head>

<PageHeader
	title={t.name}
	description={t.slug}
	crumbs={[{ label: m.console_nav_tenants(), href: resolve('/console/(area)') }]}
>
	<Chip tone={status?.tone ?? 'muted'}>{status?.label() ?? t.status}</Chip>
	<Button variant="outline" href={resolve('/console/(area)/enti/[id]/modifica', { id: t.id })}>
		<PencilIcon data-icon="inline-start" />
		{m.console_edit()}
	</Button>
	<RowMenu
		name={t.name}
		actions={archived
			? [
					...(t.archive_expired
						? []
						: [
								{
									label: m.console_restore(),
									onselect: () => act(m.console_restore(), '/restoration', m.console_restored())
								}
							]),
					{ label: m.console_delete(), onselect: () => ((confirmSlug = ''), (deleting = true)) }
				]
			: [
					t.status === 'active'
						? {
								label: m.console_deactivate(),
								onselect: () =>
									act(m.console_deactivate(), '/status', m.console_deactivated(), {
										status: 'inactive'
									})
							}
						: {
								label: m.console_activate(),
								onselect: () =>
									act(m.console_activate(), '/status', m.console_activated(), { status: 'active' })
							},
					{ label: m.arec_open(), onselect: () => (recoveryFor = t) },
					{ label: m.console_archive(), onselect: archive }
				]}
	/>
</PageHeader>

{#if error}<ErrorAlert message={error} />{/if}

{#if archived}
	<PageSection title={m.console_archived_title()}>
		{#snippet description()}
			{t.archive_expired
				? m.console_archived_expired({ date: date(t.archived_at!) })
				: m.console_archived_until({
						date: date(t.archived_at!),
						until: date(restoreUntil!)
					})}
		{/snippet}
		{#snippet action()}
			{#if !t.archive_expired}
				<Button
					variant="outline"
					onclick={() => act(m.console_restore(), '/restoration', m.console_restored())}
					>{m.console_restore()}</Button
				>
			{/if}
		{/snippet}
		<DescList
			items={[
				{
					label: m.console_export(),
					value: t.exported_at ? dateTime(t.exported_at) : m.console_export_none()
				},
				{
					label: m.console_export_downloaded(),
					value: t.export_downloaded_at ? dateTime(t.export_downloaded_at) : null
				}
			]}
		/>
		<p class="text-sm text-muted-foreground">{m.console_delete_steps()}</p>
		<div class="flex flex-wrap gap-2">
			<Button variant="outline" disabled={exporting} onclick={prepareExport}>
				{#if exporting}<Spinner data-icon="inline-start" />{/if}
				{t.exported_at ? m.console_export_again() : m.console_export_prepare()}
			</Button>
			{#if t.exported_at}
				<!-- un file dell'API, non una pagina: si scarica col cookie della console -->
				<Button
					variant="outline"
					href={exportUrl}
					download
					data-sveltekit-reload
					onclick={() => setTimeout(invalidateAll, 1500)}
				>
					<DownloadIcon data-icon="inline-start" />
					{m.console_export_download()}
				</Button>
			{/if}
		</div>
	</PageSection>
{/if}

<div class="grid gap-6 md:grid-cols-2 xl:grid-cols-3">
	<PageSection title={m.console_tenant_data()}>
		<DescList
			items={[
				{ label: m.signup_slug(), value: t.slug },
				{ label: m.console_created(), value: date(t.created_at) },
				{ label: m.console_legal_name(), value: t.legal_name },
				{ label: m.signup_legal_form(), value: t.legal_form ? legalForm : null },
				{ label: m.signup_tax_code(), value: t.tax_code },
				{ label: m.console_dpa(), value: t.dpa_version }
			]}
		/>
	</PageSection>
	<PageSection title={m.console_numbers()}>
		<DescList
			items={[
				{ label: m.console_persons(), value: number(t.persons) },
				{ label: m.console_accounts(), value: number(t.accounts) }
			]}
		/>
	</PageSection>
	<PageSection title={m.console_admins()} count={t.admins.length}>
		{#if t.admins.length}
			<ul class="flex flex-col divide-y text-sm">
				{#each t.admins as a (a.email)}
					<li class="flex flex-wrap items-baseline justify-between gap-x-3 py-2 first:pt-0">
						<span class="min-w-0">
							<span class="block font-medium">{a.name}</span>
							<span class="block break-all text-muted-foreground">{a.email}</span>
						</span>
						{#if a.status === 'invited'}
							<Chip tone="warning">{m.console_invited()}</Chip>
						{:else if a.last_login_at}
							<span class="text-xs text-muted-foreground"
								>{m.console_last_login({ date: dateTime(a.last_login_at) })}</span
							>
						{/if}
					</li>
				{/each}
			</ul>
		{:else}
			<EmptyState title={m.console_admins_empty()} />
		{/if}
	</PageSection>
</div>

<PageSection title={m.console_actions_on_tenant()}>
	{#snippet action()}
		<Button
			variant="ghost"
			size="sm"
			href={`${resolve('/console/(area)/registro')}?oggetto=tenant&id=${t.id}`}
			>{m.console_see_all()}</Button
		>
	{/snippet}
	{#if t.actions.length}
		<ActionFeed actions={t.actions} />
	{:else}
		<EmptyState title={m.console_actions_empty()} />
	{/if}
</PageSection>

<ConfirmDialog bind:confirmation />
<RecoveryDialog bind:tenant={recoveryFor} />
<FormDialog
	bind:open={deleting}
	destructive
	title={m.console_delete_title({ name: t.name })}
	description={m.console_delete_hint()}
	submitLabel={m.console_delete()}
	doneMessage={m.console_deleted()}
	onsubmit={async () => {
		await api(`/platform/tenants/${t.id}`, { method: 'DELETE', body: { slug: confirmSlug } });
		await goto(resolve('/console/(area)'));
	}}
>
	<Field.Field>
		<Field.FieldLabel for="del-slug"
			>{m.console_delete_type_slug({ slug: t.slug })}</Field.FieldLabel
		>
		<Input id="del-slug" name="slug" autocomplete="off" required bind:value={confirmSlug} />
	</Field.Field>
</FormDialog>
