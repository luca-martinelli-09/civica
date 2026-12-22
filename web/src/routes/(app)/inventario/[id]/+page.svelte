<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import { resolve } from '$app/paths';
	import { api, UserError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import LoanDialog from '#lib/components/inventory/loan-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { date, today as todayIso } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import FilesCard from '#lib/components/app/files-card.svelte';
	import type { PageProps } from './$types';

	/** La scheda di un bene: dati, QR, manutenzioni e chi l'ha avuto. */
	let { data }: PageProps = $props();
	const a = $derived(data.detail.asset);
	const custom = $derived(a.custom as Record<string, unknown>);
	/** I campi personalizzati con un valore, come «etichetta: testo» nella scheda. */
	const customFacts = $derived(
		data.fieldGroups
			.filter((g) => !g.asset_category || g.asset_category === a.category)
			.flatMap((g) => g.fields)
			.flatMap((f) => {
				const v = custom[f.key];
				if (v == null || v === '' || (Array.isArray(v) && v.length === 0)) return [];
				const item = (code: unknown) =>
					data.lists.find((l) => l.id === f.option_list_id)?.items.find((i) => i.code === code)
						?.label ?? String(code);
				const text =
					typeof v === 'boolean'
						? v
							? m.yes()
							: m.no()
						: f.type === 'date'
							? date(String(v))
							: Array.isArray(v)
								? v.map(item).join(', ')
								: f.type === 'choice'
									? item(v)
									: String(v);
				return [[f.label, text]];
			})
	);

	let loanOpen = $state(false);
	let returnOpen = $state(false);
	const current = $derived(data.detail.loans.find((l) => !l.returned_on));
	let back = $state({ on: '', condition: '', missing: [] as string[] });
	const giveBack = () =>
		api(`/asset-loans/${current!.id}/return`, {
			method: 'POST',
			body: {
				returned_on: back.on || null,
				condition_in: back.condition || null,
				note: null,
				missing_accessories: back.missing
			} satisfies Schemas['LoanReturnInput']
		});
	let confirmation = $state<Confirmation | null>(null);
	const accessoriesBack = (id: string, accessories: string[]) =>
		(confirmation = {
			title: m.loan_accessories_back(),
			detail: accessories.join(', '),
			action: m.confirm_yes(),
			run: () =>
				api(`/asset-loans/${id}/accessory-returns`, {
					method: 'POST',
					body: { accessories } satisfies Schemas['AccessoriesBack']
				})
		});
	const markSigned = () =>
		(confirmation = {
			title: m.loan_mark_signed(),
			detail: current!.holder_name,
			action: m.confirm_yes(),
			run: () => api(`/asset-loans/${current!.id}/signature`, { method: 'POST' })
		});
	// passaggio diretto a un'altra persona e addebito dei danni a chi lo ha
	let passOpen = $state(false);
	let passTo = $state<Schemas['PersonRow'] | null>(null);
	let pass = $state({ condition: '', due: '' });
	const handOver = () => {
		if (!passTo) return Promise.reject(new UserError(m.loan_handover_pick()));
		return api(`/asset-loans/${current!.id}/handover`, {
			method: 'POST',
			body: {
				person_id: passTo.id,
				condition: pass.condition || null,
				due_on: pass.due || null,
				kind: null,
				enrollment_id: null,
				deposit_cents: null
			} satisfies Schemas['LoanHandover']
		});
	};
	let harmOpen = $state(false);
	let harm = $state({ what: '', euros: null as number | null });
	const chargeDamage = () =>
		api(`/asset-loans/${current!.id}/damage`, {
			method: 'POST',
			body: {
				description: harm.what,
				amount_cents: toCents(harm.euros)
			} satisfies Schemas['LoanDamage']
		});
	let maintOpen = $state(false);
	let editing = $state<string | null>(null);
	let maint = $state({
		done_on: '',
		provider: '',
		euros: null as number | null,
		outcome: '',
		next: ''
	});
	function editMaintenance(x: Schemas['Maintenance']) {
		editing = x.id;
		maint = {
			done_on: x.done_on,
			provider: x.provider ?? '',
			euros: x.cost_cents == null ? null : x.cost_cents / 100,
			outcome: x.outcome ?? '',
			next: x.next_due ?? ''
		};
		maintOpen = true;
	}
	const saveMaintenance = () =>
		api(editing ? `/asset-maintenance/${editing}` : `/assets/${a.id}/maintenance`, {
			method: editing ? 'PUT' : 'POST',
			body: {
				done_on: maint.done_on,
				provider: maint.provider || null,
				cost_cents: maint.euros != null ? toCents(maint.euros) : null,
				outcome: maint.outcome || null,
				next_due: maint.next || null
			} satisfies Schemas['MaintenanceInput']
		});
	const loanColumns: Column<Schemas['LoanHistory']>[] = [
		{ label: m.inventory_holder(), cell: loanHolder, primary: true },
		{ label: m.loan_kind(), cell: loanKind, from: 'lg' },
		{ label: m.inventory_col_period(), cell: loanPeriod },
		{
			label: m.inventory_col_missing(),
			cell: loanMissing,
			has: (l) => l.accessories_missing.length > 0
		}
	];
	const maintColumns: Column<Schemas['Maintenance']>[] = [
		{ label: m.inventory_done_on(), cell: maintWhen, primary: true },
		{ label: m.inventory_outcome(), cell: maintOutcome, from: 'lg', has: (x) => !!x.outcome },
		{ label: m.inventory_next_check(), cell: maintNext, has: (x) => !!x.next_due },
		{
			label: m.inventory_cost(),
			cell: maintCost,
			right: true,
			end: true,
			has: (x) => x.cost_cents != null
		}
	];
	const label = (list: Schemas['AssetOption'][], code?: string | null) =>
		code ? (list.find((x) => x.code === code)?.label ?? code) : '—';
	const acquisition = $derived.by(() => {
		const q = a.acquisition as { kind?: string; supplier?: string; date?: string } | null;
		const kind = {
			purchase: m.inventory_acq_purchase,
			donation: m.inventory_acq_donation,
			grant: m.inventory_acq_grant
		}[q?.kind ?? ''];
		return kind && [kind(), q?.supplier, q?.date && date(q.date)].filter(Boolean).join(' · ');
	});
	const facts = $derived(
		[
			[m.inventory_category(), a.category_name],
			...customFacts,
			[m.inventory_serial(), a.serial_number],
			[m.inventory_location(), a.location],
			[m.inventory_condition(), label(data.options.conditions, a.condition)],
			[m.inventory_accessories(), a.accessories.join(', ')],
			[m.inventory_value(), a.value_cents != null ? money(a.value_cents) : null],
			[m.inventory_acquisition(), acquisition],
			[
				m.inventory_disposed_on(),
				a.disposed_on ? `${date(a.disposed_on)} · ${a.disposal_reason ?? ''}` : null
			]
		].filter(([, v]) => v) as [string, string][]
	);
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- le schede vengono da resolve(), più la sezione -->

{#snippet loanHolder(l: Schemas['LoanHistory'])}<span class="font-medium">{l.holder_name}</span
	>{/snippet}
{#snippet loanKind(l: Schemas['LoanHistory'])}{label(data.options.loan_kinds, l.kind)}{/snippet}
{#snippet loanPeriod(l: Schemas['LoanHistory'])}
	{date(l.starts_on)} – {l.returned_on ? date(l.returned_on) : m.inventory_still_out()}
{/snippet}
{#snippet loanMissing(l: Schemas['LoanHistory'])}
	{#if l.accessories_missing.length}
		<Badge variant="destructive">
			{m.loan_missing_list({ list: l.accessories_missing.join(', ') })}
		</Badge>
	{/if}
{/snippet}
{#snippet maintWhen(x: Schemas['Maintenance'])}{date(x.done_on)}{x.provider
		? ` · ${x.provider}`
		: ''}{/snippet}
{#snippet maintOutcome(x: Schemas['Maintenance'])}{x.outcome ?? ''}{/snippet}
{#snippet maintNext(x: Schemas['Maintenance'])}{x.next_due ? date(x.next_due) : ''}{/snippet}
{#snippet maintCost(x: Schemas['Maintenance'])}
	<span class="tabular-nums">{x.cost_cents != null ? money(x.cost_cents) : ''}</span>
{/snippet}
{#snippet maintMenu(x: Schemas['Maintenance'])}
	<RowMenu
		name={date(x.done_on)}
		actions={[{ label: m.edit(), onselect: () => editMaintenance(x) }]}
		remove={{ run: () => api(`/asset-maintenance/${x.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}
{#snippet loanMenu(l: Schemas['LoanHistory'])}
	{#if l.accessories_missing.length}
		<RowMenu
			name={l.holder_name}
			actions={[
				{
					label: m.loan_accessories_back(),
					onselect: () => accessoriesBack(l.id, l.accessories_missing)
				}
			]}
		/>
	{/if}
{/snippet}

<svelte:head><title>{a.code} · {data.site.name}</title></svelte:head>

<PageHeader
	title={a.name}
	description={a.code}
	crumbs={[{ label: m.inventory_title(), href: resolve('/(app)/inventario') }]}
>
	<Badge variant="secondary">{label(data.options.statuses, a.status)}</Badge>
	<Button variant="outline" href={resolve('/(app)/inventario/[id]/modifica', { id: a.id })}>
		<PencilIcon data-icon="inline-start" />
		{m.inventory_edit()}
	</Button>
	{#if !current && !a.disposed_on}
		<Button onclick={() => (loanOpen = true)}>{m.loan_give()}</Button>
	{/if}
</PageHeader>

<div class="grid items-start gap-4 lg:grid-cols-3">
	<div class="flex min-w-0 flex-col gap-4 lg:col-span-2">
		<PageSection title={m.inventory_data()}>
			<dl class="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1 text-sm">
				{#each facts as [k, v] (k)}
					<dt class="text-muted-foreground">{k}</dt>
					<dd>{v}</dd>
				{/each}
				<dt class="text-muted-foreground">{m.inventory_holder()}</dt>
				<dd>
					{#if a.holder_person_id}
						<a
							class="underline-offset-2 hover:underline"
							href={`${resolve('/(app)/persone/[id]', { id: a.holder_person_id })}?sezione=inventario`}
							>{a.holder_name}</a
						>
					{:else}
						{a.holder_name ?? '—'}
					{/if}
				</dd>
			</dl>
			{#if current}
				<div class="mt-4 flex flex-col gap-2 rounded-md border p-3 text-sm">
					<span>
						{m.loan_current({
							kind: label(data.options.loan_kinds, current.kind),
							date: date(current.starts_on)
						})}
						{current.due_on ? ` · ${m.loan_until({ date: date(current.due_on) })}` : ''}
					</span>
					<span class="text-muted-foreground">
						{current.signed_received_on
							? m.loan_signed_on({ date: date(current.signed_received_on) })
							: m.loan_not_signed()}
					</span>
					<div class="flex flex-wrap gap-2">
						<Button
							size="sm"
							variant="outline"
							href={`/api/asset-loans/${current.id}/pdf`}
							download
						>
							<FileDownIcon data-icon="inline-start" />
							{m.loan_pdf()}
						</Button>
						{#if !current.signed_received_on}
							<Button size="sm" variant="ghost" onclick={markSigned}>{m.loan_mark_signed()}</Button>
						{/if}
						<Button
							size="sm"
							variant="outline"
							onclick={() => (
								(back = {
									on: todayIso(),
									condition: a.condition,
									missing: []
								}),
								(returnOpen = true)
							)}
						>
							{m.loan_return()}
						</Button>
						<Button
							size="sm"
							variant="outline"
							onclick={() => (
								(pass = { condition: a.condition, due: '' }),
								(passTo = null),
								(passOpen = true)
							)}
						>
							{m.loan_handover()}
						</Button>
						<Button
							size="sm"
							variant="ghost"
							onclick={() => ((harm = { what: '', euros: null }), (harmOpen = true))}
						>
							{m.loan_damage()}
						</Button>
					</div>
				</div>
			{/if}
		</PageSection>

		<PageSection bare title={m.inventory_maintenance()}>
			{#snippet action()}
				<Button
					size="sm"
					variant="outline"
					onclick={() => (
						(editing = null),
						(maint = {
							done_on: todayIso(),
							provider: '',
							euros: null,
							outcome: '',
							next: ''
						}),
						(maintOpen = true)
					)}
				>
					{m.inventory_maintenance_add()}
				</Button>
			{/snippet}
			<DataTable
				rows={data.detail.maintenance}
				key={(x) => x.id}
				label={m.inventory_maintenance()}
				columns={maintColumns}
				menu={maintMenu}
				empty={{ title: m.inventory_maintenance_none() }}
			/>
		</PageSection>

		<PageSection bare title={m.inventory_history()}>
			<DataTable
				rows={data.detail.loans}
				key={(l) => l.id}
				name={(l) => l.holder_name}
				label={m.inventory_history()}
				columns={loanColumns}
				menu={loanMenu}
				empty={{ title: m.inventory_history_none() }}
			/>
		</PageSection>
	</div>

	<div class="flex min-w-0 flex-col gap-4">
		<PageSection title={m.inventory_qr()}>
			{#snippet description()}{m.inventory_qr_hint()}{/snippet}
			<div class="flex flex-col items-center gap-2">
				<div class="size-40 rounded-md bg-white p-2 [&_svg]:size-full">
					<!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG del QR generato dal server, senza testo dell'utente -->
					{@html data.detail.qr_svg}
				</div>
				<span class="font-mono">{a.code}</span>
			</div>
		</PageSection>
		<FilesCard
			title={m.inventory_files()}
			hint={m.inventory_files_hint()}
			empty={m.inventory_files_empty()}
			upload={`/assets/${data.detail.asset.id}/files`}
			path="/asset-files"
			files={data.files}
		/>
	</div>
</div>

<FormDialog
	bind:open={maintOpen}
	title={editing ? m.inventory_maintenance_edit() : m.inventory_maintenance_add()}
	onsubmit={saveMaintenance}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="mt-done">{m.inventory_done_on()}</Field.FieldLabel>
				<DatePicker id="mt-done" required bind:value={maint.done_on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="mt-provider">{m.inventory_provider()}</Field.FieldLabel>
				<Input id="mt-provider" bind:value={maint.provider} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="mt-cost">{m.inventory_cost()}</Field.FieldLabel>
				<Input id="mt-cost" type="number" min="0" step="0.01" bind:value={maint.euros} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="mt-next">{m.inventory_next_check()}</Field.FieldLabel>
				<DatePicker id="mt-next" bind:value={maint.next} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="mt-outcome">{m.inventory_outcome()}</Field.FieldLabel>
			<Input id="mt-outcome" bind:value={maint.outcome} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<LoanDialog bind:open={loanOpen} asset={a} options={data.options} />

<FormDialog bind:open={passOpen} title={m.loan_handover()} onsubmit={handOver}>
	<Field.FieldGroup>
		<PersonPicker id="pass-to" label={m.loan_handover_to()} bind:person={passTo} />
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="pass-condition">{m.loan_condition_in()}</Field.FieldLabel>
				<Choice
					id="pass-condition"
					items={data.options.conditions.map((c) => ({ value: c.code, label: c.label }))}
					bind:value={pass.condition}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pass-due">{m.loan_handover_due()}</Field.FieldLabel>
				<DatePicker id="pass-due" bind:value={pass.due} />
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.loan_handover_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>

<FormDialog bind:open={harmOpen} title={m.loan_damage()} onsubmit={chargeDamage}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="harm-what">{m.loan_damage_what()}</Field.FieldLabel>
			<Input id="harm-what" required maxlength={200} bind:value={harm.what} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="harm-euros">{m.loan_damage_amount()}</Field.FieldLabel>
			<Input
				id="harm-euros"
				type="number"
				min="0.01"
				step="0.01"
				required
				bind:value={harm.euros}
			/>
		</Field.Field>
		<Field.FieldDescription>{m.loan_damage_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>

<FormDialog bind:open={returnOpen} title={m.loan_return()} onsubmit={giveBack}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="ret-on">{m.loan_returned_on()}</Field.FieldLabel>
				<DatePicker id="ret-on" required bind:value={back.on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ret-condition">{m.loan_condition_in()}</Field.FieldLabel>
				<Choice
					id="ret-condition"
					items={data.options.conditions.map((c) => ({ value: c.code, label: c.label }))}
					bind:value={back.condition}
				/>
			</Field.Field>
		</div>
		{#if current?.accessories.length}
			<Field.FieldSet>
				<Field.FieldLegend variant="label">{m.loan_missing_accessories()}</Field.FieldLegend>
				<Field.FieldDescription>{m.loan_missing_accessories_hint()}</Field.FieldDescription>
				<div data-slot="checkbox-group" class="flex flex-col">
					{#each current.accessories as acc (acc)}
						<label class="flex min-h-9 items-center gap-2 text-sm">
							<Checkbox
								checked={back.missing.includes(acc)}
								onCheckedChange={(on) =>
									(back.missing = on
										? [...back.missing, acc]
										: back.missing.filter((x) => x !== acc))}
							/>
							{acc}
						</label>
					{/each}
				</div>
			</Field.FieldSet>
		{/if}
		<Field.FieldDescription>{m.loan_return_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>

<ConfirmDialog bind:confirmation />
