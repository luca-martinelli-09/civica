<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import DownloadIcon from '@lucide/svelte/icons/download';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { permissionLabel } from '#lib/permissions.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	/** Da dove viene la configurazione da provare: un file caricato o un profilo. */
	let source = $state<{ label: string; profile?: string } | null>(null);
	let yaml = $state('');
	let code = $state('');
	let confirm = $state<string[]>([]);
	let report = $state<Schemas['ConfigImportReport'] | null>(null);
	let applied = $state(false);
	let error = $state<string | null>(null);
	let pending = $state(false);

	async function pick(event: Event) {
		const file = (event.currentTarget as HTMLInputElement).files?.[0];
		yaml = file ? await file.text() : '';
		source = file ? { label: m.config_source_file({ name: file.name }) } : null;
		report = null;
		applied = false;
		confirm = [];
	}

	async function run(mode: 'dry_run' | 'apply') {
		pending = true;
		error = null;
		try {
			const common = { mode, code: mode === 'apply' ? code : null, confirm };
			report = await api<Schemas['ConfigImportReport']>(
				source?.profile ? `/profiles/${source.profile}/application` : '/config/import',
				{ method: 'POST', body: source?.profile ? common : { ...common, yaml } }
			);
			applied = mode === 'apply';
			if (applied) code = '';
		} catch (e) {
			report = null;
			error =
				e instanceof ApiError
					? e.detail
						? `${e.message} ${e.detail}`
						: e.message
					: m.error_internal();
		} finally {
			pending = false;
		}
	}

	function tryProfile(p: Schemas['ProfileInfo']) {
		source = { label: m.profiles_source({ name: p.name }), profile: p.code };
		report = null;
		applied = false;
		confirm = [];
		run('dry_run');
	}

	const toggle = (perm: string, on: boolean) =>
		(confirm = on ? [...confirm, perm] : confirm.filter((p) => p !== perm));
	const sectionsWithChanges = $derived(
		report?.sections.filter((s) => s.added.length + s.changed.length + s.removed.length > 0) ?? []
	);

	type P = Schemas['ProfileInfo'];
	const columns: Column<P>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.set_col_status(), cell: statusCell, end: true, has: (p) => !!p.applied_version }
	];
</script>

{#snippet nameCell(p: P)}
	<span class="flex flex-col">
		<span class="font-medium">{p.name}</span>
		<span class="text-sm text-muted-foreground">{p.description}</span>
	</span>
{/snippet}
{#snippet statusCell(p: P)}
	{#if p.applied_version}
		<span class="flex flex-wrap gap-1">
			<Badge variant="secondary">{m.profiles_applied({ version: p.applied_version })}</Badge>
			{#if p.applied_version < p.version}<Badge>{m.profiles_update({ version: p.version })}</Badge
				>{/if}
		</span>
	{:else}—{/if}
{/snippet}
{#snippet menu(p: P)}
	<RowMenu
		name={p.name}
		actions={[
			{ label: m.profiles_try({ name: p.name }), onselect: () => tryProfile(p), disabled: pending }
		]}
	/>
{/snippet}

<svelte:head><title>{m.config_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.config_title()} description={m.config_description()} />

<div class="flex flex-col gap-4">
	<PageSection bare title={m.profiles_title()}>
		{#snippet description()}{m.profiles_description()}{/snippet}
		<DataTable
			rows={data.profiles}
			key={(p) => p.code}
			name={(p) => p.name}
			label={m.profiles_title()}
			{columns}
			{menu}
		/>
	</PageSection>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.config_export()}</h2></Card.Title>
			<Card.Description>{m.exp_backup_moved()}</Card.Description>
		</Card.Header>
		<Card.Footer class="flex flex-wrap gap-2">
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve() -->
			<Button variant="outline" href={`${resolve('/(app)/esportazioni')}?vista=backup`}>
				<DownloadIcon data-icon="inline-start" />
				{m.exp_title()}
			</Button>
			<Button variant="ghost" href="/api/config/schema" target="_blank">{m.config_schema()}</Button>
		</Card.Footer>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.config_import()}</h2></Card.Title>
			<Card.Description>{m.config_import_description()}</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col gap-4">
			<Field.Field>
				<Field.FieldLabel for="config-file">{m.config_file()}</Field.FieldLabel>
				<Input id="config-file" type="file" accept=".yaml,.yml" onchange={pick} />
			</Field.Field>
			{#if source}<p class="text-sm font-medium">{source.label}</p>{/if}
			{#if error}<ErrorAlert message={error} />{/if}
			{#if applied}
				<Alert.Root>
					<CircleCheckIcon />
					<Alert.Title>{m.config_applied()}</Alert.Title>
				</Alert.Root>
			{:else if report}
				<Alert.Root>
					<CircleCheckIcon />
					<Alert.Title>{m.config_valid()}</Alert.Title>
				</Alert.Root>
			{/if}
			{#if report}
				<ul class="flex flex-col divide-y rounded-md border text-sm">
					{#each sectionsWithChanges as s (s.section)}
						<li class="flex flex-col gap-1 px-3 py-2">
							<span class="font-mono text-xs font-medium">{s.section}</span>
							{#if s.added.length}<span>{m.config_added({ items: s.added.join(', ') })}</span>{/if}
							{#if s.changed.length}<span>{m.config_changed({ items: s.changed.join(', ') })}</span
								>{/if}
							{#if s.removed.length}
								<span class="text-muted-foreground">
									{m.config_removed({ items: s.removed.join(', ') })}
								</span>
							{/if}
						</li>
					{:else}
						<li class="px-3 py-2 text-muted-foreground">{m.config_unchanged()}</li>
					{/each}
				</ul>
				{#if report.ignored.length}
					<p class="text-sm text-muted-foreground">
						{m.config_ignored({ items: report.ignored.join(', ') })}
					</p>
				{/if}
				{#if report.pending_permissions.length && !applied}
					<Field.FieldSet>
						<Field.FieldLegend variant="label">{m.config_pending()}</Field.FieldLegend>
						<Field.FieldDescription>{m.config_pending_hint()}</Field.FieldDescription>
						{#each report.pending_permissions as p (p)}
							{@const [role, perm] = p.split(':')}
							<Field.Field orientation="horizontal">
								<Checkbox
									id="confirm-{p}"
									checked={confirm.includes(p)}
									onCheckedChange={(on) => toggle(p, on)}
								/>
								<Field.FieldLabel for="confirm-{p}" class="font-normal">
									{role} · {permissionLabel(perm)}
								</Field.FieldLabel>
							</Field.Field>
						{/each}
					</Field.FieldSet>
				{/if}
				{#if !applied}
					<Field.Field class="sm:max-w-xs">
						<Field.FieldLabel for="config-code">{m.config_code()}</Field.FieldLabel>
						<Input id="config-code" autocomplete="one-time-code" bind:value={code} />
						<Field.FieldDescription>{m.config_code_hint()}</Field.FieldDescription>
					</Field.Field>
				{/if}
			{/if}
		</Card.Content>
		<Card.Footer class="flex flex-wrap gap-2">
			<Button
				variant="outline"
				disabled={!source || (!source.profile && !yaml) || pending}
				onclick={() => run('dry_run')}
			>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.config_try()}
			</Button>
			<Button disabled={!report || applied || !code || pending} onclick={() => run('apply')}>
				{m.config_apply()}
			</Button>
		</Card.Footer>
	</Card.Root>
</div>
