<script lang="ts">
	import { invalidateAll } from '$app/navigation';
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
	import { columnLabel } from '#lib/person-columns.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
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
	const when = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });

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
			report = await api<Schemas['GuidedImportReport']>(`/imports/${upload.id}/run`, {
				method: 'POST',
				body: { mapping, dry_run: dryRun } satisfies Schemas['ImportRunInput']
			});
			if (!dryRun) {
				upload = null;
				await invalidateAll();
			}
		} catch (e) {
			fail(e);
		} finally {
			pending = false;
		}
	}

	async function undo(r: Schemas['ImportRunSummary']) {
		error = null;
		try {
			await api(`/imports/${r.id}/undo`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			fail(e);
		}
	}
	const translate = (code: string) => new ApiError(400, code).message;
</script>

<svelte:head>
	<title>{m.imp_title()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.imp_title()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.imp_description()}</p>
</header>

<div class="flex max-w-4xl flex-col gap-4">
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
		<Card.Root>
			<Card.Header>
				<Card.Title>
					<h2>{report.dry_run ? m.imp_report_dry() : m.imp_report_done()}</h2>
				</Card.Title>
				<Card.Description>
					{#if report.balanced}
						<Badge variant="secondary"><CircleCheckIcon /> {m.imp_balanced()}</Badge>
					{:else}
						<Badge variant="destructive">{m.imp_unbalanced()}</Badge>
					{/if}
				</Card.Description>
			</Card.Header>
			<Card.Content class="flex flex-col gap-4 text-sm">
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head></Table.Head>
							<Table.Head class="text-right">{m.imp_rows()}</Table.Head>
							{#if amounts}<Table.Head class="text-right">{m.imp_amount()}</Table.Head>{/if}
						</Table.Row>
					</Table.Header>
					<Table.Body>
						<Table.Row>
							<Table.Cell>{m.imp_in_file()}</Table.Cell>
							<Table.Cell class="text-right tabular-nums">{report.rows}</Table.Cell>
							{#if amounts}<Table.Cell class="text-right tabular-nums"
									>{money(report.file_amount_cents)}</Table.Cell
								>{/if}
						</Table.Row>
						<Table.Row>
							<Table.Cell>{m.imp_rejected()}</Table.Cell>
							<Table.Cell class="text-right tabular-nums"
								>{report.errors.filter((e) => e.code !== 'import.warning').length}</Table.Cell
							>
							{#if amounts}<Table.Cell class="text-right tabular-nums"
									>{money(report.rejected_amount_cents)}</Table.Cell
								>{/if}
						</Table.Row>
						<Table.Row>
							<Table.Cell>{m.imp_in_db()}</Table.Cell>
							<Table.Cell class="text-right tabular-nums">{report.imported_in_db}</Table.Cell>
							{#if amounts}<Table.Cell class="text-right tabular-nums"
									>{money(report.imported_amount_cents)}</Table.Cell
								>{/if}
						</Table.Row>
					</Table.Body>
				</Table.Root>
				<p class="text-muted-foreground">
					{m.imp_persons({ created: report.persons_created, matched: report.persons_matched })}
					{#if report.already_imported}· {m.imp_already({ count: report.already_imported })}{/if}
				</p>
				{#if report.errors.length}
					<Table.Root>
						<Table.Header>
							<Table.Row>
								<Table.Head>{m.import_line()}</Table.Head>
								<Table.Head>{m.import_problem()}</Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each report.errors as e, i (i)}
								<Table.Row>
									<Table.Cell>{e.reference ?? e.line}</Table.Cell>
									<Table.Cell
										class={e.code === 'import.warning'
											? 'whitespace-normal text-muted-foreground'
											: 'whitespace-normal text-destructive'}
									>
										{translate(e.code)}{e.detail ? ` · ${e.detail}` : ''}
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
					</Table.Root>
				{/if}
			</Card.Content>
		</Card.Root>
	{/if}

	{#if data.runs.length}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.imp_history()}</h2></Card.Title>
				<Card.Description>{m.imp_history_hint()}</Card.Description>
			</Card.Header>
			<Card.Content class="px-0">
				<Table.Root>
					<Table.Body>
						{#each data.runs as r (r.id)}
							<Table.Row>
								<Table.Cell>
									<span class="block font-medium">{r.file_name}</span>
									<span class="text-xs text-muted-foreground"
										>{runKind(r.kind)} · {when(r.created_at)}</span
									>
								</Table.Cell>
								<Table.Cell>
									{#if r.report}{m.imp_summary({
											imported: r.report.imported,
											rows: r.report.rows
										})}{/if}
								</Table.Cell>
								<Table.Cell>
									<Badge variant={r.status === 'done' ? 'secondary' : 'outline'}
										>{statuses[r.status]?.() ?? r.status}</Badge
									>
								</Table.Cell>
								<Table.Cell class="text-right">
									{#if r.status === 'done' && r.undo_until && new Date(r.undo_until) > new Date()}
										<Button size="sm" variant="outline" onclick={() => undo(r)}
											>{m.imp_undo({ date: when(r.undo_until) })}</Button
										>
									{/if}
								</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</Card.Content>
		</Card.Root>
	{/if}
</div>
