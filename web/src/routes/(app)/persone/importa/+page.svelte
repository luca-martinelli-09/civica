<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import UploadIcon from '@lucide/svelte/icons/upload';
	import { ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { columnLabel } from '#lib/person-columns.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let file = $state<File | null>(null);
	let report = $state<Schemas['ImportReport'] | null>(null);
	let done = $state(false);
	let pending = $state(false);
	let error = $state<string | null>(null);

	const translate = (code: string) => new ApiError(400, code).message;
	const errors = $derived(report?.rows.filter((r) => r.error || r.warning) ?? []);
	type Row = Schemas['ImportReport']['rows'][number];
	const columns: Column<Row>[] = [
		{ label: m.import_line(), cell: lineCell, end: true },
		{ label: m.people_name(), cell: nameCell, primary: true },
		{ label: m.import_problem(), cell: problemCell }
	];

	/** Il file va al server due volte: prima l'anteprima, poi l'import delle righe valide. */
	async function send(dryRun: boolean) {
		if (!file) return;
		pending = true;
		error = null;
		try {
			const res = await fetch(`/api/persons/import?dry_run=${dryRun}`, {
				method: 'POST',
				headers: { 'content-type': 'application/octet-stream' },
				body: file
			});
			const body = await res.json();
			if (!res.ok) throw new ApiError(res.status, body?.error?.code ?? 'internal');
			report = body;
			done = !dryRun;
		} catch (e) {
			report = null;
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}

	function pick(event: Event) {
		file = (event.currentTarget as HTMLInputElement).files?.[0] ?? null;
		report = null;
		done = false;
		send(true);
	}
</script>

{#snippet lineCell(row: Row)}{row.line}{/snippet}
{#snippet nameCell(row: Row)}{row.last_name} {row.first_name}{/snippet}
{#snippet problemCell(row: Row)}
	<span class={row.error ? 'text-destructive' : 'text-muted-foreground'}>
		{translate(row.error ?? row.warning ?? '')}
	</span>
{/snippet}

<svelte:head>
	<title>{m.import_title()} · {data.site.name}</title>
</svelte:head>

<PageHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=persone` }]}
	title={m.import_title()}
	description={m.import_description()}
/>

<div class="flex flex-col gap-4">
	<Card.Root>
		<Card.Content>
			<Field.Field>
				<Field.FieldLabel for="import-file">{m.import_file()}</Field.FieldLabel>
				<Input id="import-file" type="file" accept=".csv,.xlsx" onchange={pick} />
				<Field.FieldDescription>{m.import_file_hint()}</Field.FieldDescription>
			</Field.Field>
		</Card.Content>
	</Card.Root>

	{#if error}<ErrorAlert message={error} />{/if}
	{#if pending}<Spinner />{/if}

	{#if report && done}
		<Alert.Root>
			<UploadIcon />
			<Alert.Title>{m.import_done({ count: report.created })}</Alert.Title>
			<Alert.Description>
				{#if report.rows.some((r) => r.error)}
					{m.import_skipped({ count: report.rows.filter((r) => r.error).length })}
				{/if}
			</Alert.Description>
		</Alert.Root>
		<Button class="self-start" href={`${resolve('/(app)/anagrafica')}?tipo=persone`}
			>{m.trash_back()}</Button
		>
	{:else if report}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.import_preview()}</h2></Card.Title>
				<Card.Description>
					{m.import_summary({
						valid: report.valid,
						errors: report.rows.filter((r) => r.error).length
					})}
				</Card.Description>
			</Card.Header>
			<Card.Content class="flex flex-col gap-3 text-sm">
				<div class="flex flex-wrap gap-1">
					{#each report.columns as column (column.header)}
						<Badge variant="secondary">{column.header} → {columnLabel(column.field)}</Badge>
					{/each}
					{#each report.ignored_columns as column (column)}
						<Badge variant="outline">{m.import_ignored({ column })}</Badge>
					{/each}
				</div>
			</Card.Content>
			<Card.Footer>
				<Button disabled={pending || report.valid === 0} onclick={() => send(false)}>
					{#if pending}<Spinner data-icon="inline-start" />{/if}
					{m.import_confirm({ count: report.valid })}
				</Button>
			</Card.Footer>
		</Card.Root>
		{#if errors.length}
			<PageSection bare title={m.import_rows_to_check()} count={errors.length}>
				<DataTable
					rows={errors}
					key={(r) => String(r.line)}
					label={m.import_rows_to_check()}
					{columns}
				/>
			</PageSection>
		{/if}
	{/if}
</div>
