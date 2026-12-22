<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { reload } from '#lib/reload.js';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { columnLabel } from '#lib/person-columns.js';
	import { date as when } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Import guidato: file, abbinamento delle colonne, prova a vuoto con la quadratura, import, annullamento. */
	let { data }: PageProps = $props();

	type Kind = Schemas['ImportKind'];
	const kinds: Record<Kind, () => string> = {
		members: m.imp_kind_members,
		installments: m.imp_kind_installments,
		loans: m.imp_kind_loans
	};
	const own: Record<string, () => string> = {
		membership_type: m.imp_field_membership_type,
		admitted_on: m.imp_field_admitted_on,
		category: m.imp_field_category,
		member_number: m.imp_field_member_number,
		admission_ref: m.imp_field_admission_ref,
		fee_amount: m.imp_field_fee_amount,
		fee_paid_on: m.imp_field_fee_paid_on,
		fee_method: m.imp_field_fee_method,
		period_start: m.imp_field_period_start,
		period_end: m.imp_field_period_end,
		external_ref: m.imp_field_external_ref,
		description: m.imp_field_description,
		amount: m.imp_field_amount,
		due_date: m.imp_field_due_date,
		section: m.imp_field_section,
		nature: m.imp_field_nature,
		asset: m.imp_field_asset,
		starts_on: m.imp_field_starts_on,
		due_on: m.imp_field_due_on,
		kind: m.imp_field_kind,
		deposit: m.imp_field_deposit
	};
	const fieldLabel = (code: string) => own[code]?.() ?? columnLabel(code);
	const statuses: Record<string, () => string> = {
		ready: m.imp_status_ready,
		done: m.imp_status_done,
		undone: m.imp_status_undone
	};

	let kind = $state<Kind>('members');
	let upload = $state<Schemas['ImportUpload'] | null>(null);
	let mapping = $state<Record<string, string>>({});
	let saved = $state<Schemas['ImportMapping'][]>([]);
	let mappingName = $state('');
	let report = $state<Schemas['GuidedImportReport'] | null>(null);
	const amounts = $derived(kind !== 'members');
	// gli import da CiviCRM fatti prima restano nello storico col loro nome
	const runKind = (k: string) =>
		k === 'civicrm' ? m.imp_civi_title() : (kinds[k as Kind]?.() ?? k);
	let pending = $state(false);
	let error = $state<string | null>(null);
	const fail = (e: unknown) =>
		(error =
			e instanceof ApiError
				? [e.message, e.detail].filter(Boolean).join(' · ')
				: m.error_internal());

	const missing = $derived(
		upload?.fields.filter((f) => f.required && !Object.values(mapping).includes(f.code)) ?? []
	);

	$effect(() => {
		api<Schemas['ImportMapping'][]>(`/import-mappings?kind=${kind}`)
			.then((s) => (saved = s))
			.catch(fail);
	});

	async function pick(event: Event) {
		const file = (event.currentTarget as HTMLInputElement).files?.[0];
		if (!file) return;
		pending = true;
		error = null;
		report = null;
		try {
			const res = await fetch(
				`/api/imports?kind=${kind}&file_name=${encodeURIComponent(file.name)}`,
				{ method: 'POST', headers: { 'content-type': 'application/octet-stream' }, body: file }
			);
			const body = await res.json();
			if (!res.ok) throw new ApiError(res.status, body?.error?.code ?? 'internal');
			upload = body;
			mapping = { ...body.mapping };
		} catch (e) {
			upload = null;
			fail(e);
		} finally {
			pending = false;
		}
	}

	function applySaved(name: string) {
		const s = saved.find((x) => x.name === name);
		if (!s || !upload) return;
		mappingName = name;
		mapping = Object.fromEntries(upload.headers.map((h) => [h, s.mapping[h] ?? mapping[h] ?? '']));
	}

	async function saveMapping() {
		error = null;
		try {
			await api('/import-mappings', {
				method: 'PUT',
				body: { kind, name: mappingName, mapping } satisfies Schemas['ImportMapping']
			});
			saved = await api<Schemas['ImportMapping'][]>(`/import-mappings?kind=${kind}`);
		} catch (e) {
			fail(e);
		}
	}

	async function run(dryRun: boolean) {
		if (!upload) return;
		pending = true;
		error = null;
		try {
			report = await api<Schemas['GuidedImportReport']>(`/imports/${upload.id}/runs`, {
				method: 'POST',
				body: { mapping, dry_run: dryRun } satisfies Schemas['ImportRunInput']
			});
			if (!dryRun) {
				upload = null;
				await reload();
			}
		} catch (e) {
			fail(e);
		} finally {
			pending = false;
		}
	}

	let ask = $state<Confirmation | null>(null);
	const undo = (r: Schemas['ImportRunSummary']) =>
		(ask = {
			title: m.imp_undo({ date: when(r.undo_until!) }),
			detail: r.file_name,
			run: () => api(`/imports/${r.id}/reversal`, { method: 'POST' })
		});

	type Line = { label: string; rows: number; cents: number };
	const lines = $derived<Line[]>(
		report
			? [
					{ label: m.imp_in_file(), rows: report.rows, cents: report.file_amount_cents },
					{
						label: m.imp_rejected(),
						rows: report.errors.filter((e) => e.code !== 'import.warning').length,
						cents: report.rejected_amount_cents
					},
					{ label: m.imp_in_db(), rows: report.imported_in_db, cents: report.imported_amount_cents }
				]
			: []
	);
	const reportColumns = $derived<Column<Line>[]>([
		{ label: '', cell: lineLabel, primary: true },
		{ label: m.imp_rows(), cell: lineRows, right: true },
		...(amounts ? [{ label: m.imp_amount(), cell: lineAmount, right: true }] : [])
	]);
	type Problem = Schemas['GuidedImportReport']['errors'][number];
	const problemColumns: Column<Problem>[] = [
		{ label: m.import_line(), cell: lineRef, primary: true },
		{ label: m.import_problem(), cell: problemCell }
	];
	type Run = Schemas['ImportRunSummary'];
	const runColumns: Column<Run>[] = [
		{ label: m.import_file(), cell: runFile, primary: true },
		{ label: m.imp_rows(), cell: runSummary, has: (r) => !!r.report },
		{ label: m.set_col_status(), cell: runStatus, end: true }
	];
	const canUndo = (r: Run) =>
		r.status === 'done' && !!r.undo_until && new Date(r.undo_until) > new Date();
	const translate = (code: string) => new ApiError(400, code).message;
</script>

{#snippet lineLabel(l: Line)}{l.label}{/snippet}
{#snippet lineRows(l: Line)}{l.rows}{/snippet}
{#snippet lineAmount(l: Line)}{money(l.cents)}{/snippet}
{#snippet lineRef(e: Problem)}{e.reference ?? e.line}{/snippet}
{#snippet problemCell(e: Problem)}
	<span class={e.code === 'import.warning' ? 'text-muted-foreground' : 'text-destructive'}>
		{translate(e.code)}{e.detail ? ` · ${e.detail}` : ''}
	</span>
{/snippet}
{#snippet runFile(r: Run)}
	<span class="block font-medium">{r.file_name}</span>
	<span class="text-xs text-muted-foreground">{runKind(r.kind)} · {when(r.created_at)}</span>
{/snippet}
{#snippet runSummary(r: Run)}
	{#if r.report}{m.imp_summary({ imported: r.report.imported, rows: r.report.rows })}{/if}
{/snippet}
{#snippet runStatus(r: Run)}
	<Badge variant={r.status === 'done' ? 'secondary' : 'outline'}
		>{statuses[r.status]?.() ?? r.status}</Badge
	>
{/snippet}
{#snippet runMenu(r: Run)}
	{#if canUndo(r)}
		<RowMenu
			name={r.file_name}
			actions={[{ label: m.imp_undo({ date: when(r.undo_until!) }), onselect: () => undo(r) }]}
		/>
	{:else if r.status !== 'done'}
		<!-- un file mai importato (o un import annullato) si elimina, col file -->
		<RowMenu
			name={r.file_name}
			remove={{ run: () => api(`/imports/${r.id}`, { method: 'DELETE' }) }}
		/>
	{/if}
{/snippet}

<svelte:head>
	<title>{m.imp_title()} · {data.site.name}</title>
</svelte:head>

<PageHeader title={m.imp_title()} description={m.imp_description()} />

<div class="flex flex-col gap-4">
	<Card.Root>
		<Card.Content>
			<Field.FieldGroup>
				<div class="grid gap-4 sm:grid-cols-2">
					<Field.Field>
						<Field.FieldLabel for="imp-kind">{m.imp_kind()}</Field.FieldLabel>
						<Choice
							id="imp-kind"
							items={Object.entries(kinds).map(([code, label]) => ({
								value: code,
								label: label()
							}))}
							bind:value={kind}
							onchange={() => ((upload = null), (report = null))}
						/>
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="imp-file">{m.import_file()}</Field.FieldLabel>
						<Input id="imp-file" type="file" accept=".csv,.xlsx" onchange={pick} />
					</Field.Field>
				</div>
				<Field.FieldDescription>{m.imp_file_hint()}</Field.FieldDescription>
			</Field.FieldGroup>
		</Card.Content>
	</Card.Root>

	{#if error}<ErrorAlert message={error} />{/if}
	{#if pending}<Spinner />{/if}

	{#if upload}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.imp_mapping()}</h2></Card.Title>
				<Card.Description>{m.imp_mapping_hint({ rows: upload.rows })}</Card.Description>
			</Card.Header>
			<Card.Content class="flex flex-col gap-4">
				{#if saved.length}
					<Field.Field class="max-w-sm">
						<Field.FieldLabel for="imp-saved">{m.imp_saved()}</Field.FieldLabel>
						<Choice
							id="imp-saved"
							items={[
								{ value: '', label: '—' },
								...saved.map((s) => ({ value: s.name, label: s.name }))
							]}
							onchange={(v) => applySaved(v)}
						/>
					</Field.Field>
				{/if}
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head>{m.imp_column()}</Table.Head>
							<Table.Head>{m.imp_example()}</Table.Head>
							<Table.Head>{m.imp_field()}</Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each upload.headers as header, i (header)}
							<Table.Row>
								<Table.Cell class="font-medium">{header}</Table.Cell>
								<Table.Cell class="text-muted-foreground">{upload.sample[0]?.[i] ?? ''}</Table.Cell>
								<Table.Cell>
									<Choice
										class="w-fit"
										aria-label={header}
										items={[
											{ value: '', label: m.imp_ignore() },
											...upload.fields.map((f) => ({
												value: f.code,
												label: `${fieldLabel(f.code)}${f.required ? ' *' : ''}`
											}))
										]}
										value={mapping[header] ?? ''}
										onchange={(v) => (mapping = { ...mapping, [header]: v })}
									/>
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
				{#if missing.length}
					<Alert.Root variant="destructive">
						<TriangleAlertIcon />
						<Alert.Title
							>{m.imp_missing({
								fields: missing.map((f) => fieldLabel(f.code)).join(', ')
							})}</Alert.Title
						>
					</Alert.Root>
				{/if}
			</Card.Content>
			<Card.Footer class="flex flex-wrap justify-between gap-2">
				<div class="flex gap-2">
					<Input
						class="w-56"
						aria-label={m.imp_mapping_name()}
						placeholder={m.imp_mapping_name()}
						bind:value={mappingName}
					/>
					<Button variant="outline" disabled={!mappingName.trim()} onclick={saveMapping}
						>{m.imp_save_mapping()}</Button
					>
				</div>
				<div class="flex gap-2">
					<Button
						variant="outline"
						disabled={pending || missing.length > 0}
						onclick={() => run(true)}>{m.imp_dry_run()}</Button
					>
					<Button
						disabled={pending || missing.length > 0 || !report?.dry_run}
						onclick={() => run(false)}>{m.imp_run()}</Button
					>
				</div>
			</Card.Footer>
		</Card.Root>
	{/if}

	{#if report}
		<PageSection bare title={report.dry_run ? m.imp_report_dry() : m.imp_report_done()}>
			{#snippet description()}
				{#if report!.balanced}
					<Badge variant="secondary"><CircleCheckIcon /> {m.imp_balanced()}</Badge>
				{:else}
					<Badge variant="destructive">{m.imp_unbalanced()}</Badge>
				{/if}
			{/snippet}
			<DataTable
				rows={lines}
				key={(l) => l.label}
				label={m.imp_report_dry()}
				columns={reportColumns}
			/>
			<p class="text-sm text-muted-foreground">
				{m.imp_persons({ created: report.persons_created, matched: report.persons_matched })}
				{#if report.already_imported}· {m.imp_already({ count: report.already_imported })}{/if}
			</p>
			{#if report.errors.length}
				<DataTable
					rows={report.errors}
					key={(e) => `${e.line}-${e.code}-${e.detail ?? ''}`}
					label={m.import_problem()}
					columns={problemColumns}
				/>
			{/if}
		</PageSection>
	{/if}

	{#if data.runs.total}
		<PageSection bare title={m.imp_history()} count={data.runs.total}>
			{#snippet description()}{m.imp_history_hint()}{/snippet}
			<DataTable
				rows={data.runs.items}
				key={(r) => r.id}
				name={(r) => r.file_name}
				label={m.imp_history()}
				columns={runColumns}
				menu={runMenu}
			/>
			<Pagination total={data.runs.total} perPage={data.runs.per_page} />
		</PageSection>
	{/if}
</div>

<ConfirmDialog bind:confirmation={ask} />
