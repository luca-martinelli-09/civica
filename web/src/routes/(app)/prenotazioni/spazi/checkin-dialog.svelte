<script lang="ts">
	import DateTimePicker from '#lib/components/app/date-time-picker.svelte';
	import XIcon from '@lucide/svelte/icons/x';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ScanResult from '#lib/components/checkin/scan-result.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	/** Ingressi di uno spazio o evento: le liste, il passaggio dallo sportello e i codici dei
	 * volontari. */
	let { space = $bindable() }: { space: Schemas['Space'] | null } = $props();

	let lists = $state<Schemas['CheckinList'][]>([]);
	const reload = async () => {
		if (space) lists = await api<Schemas['CheckinList'][]>(`/spaces/${space.id}/checkin-lists`);
	};
	$effect(() => {
		if (space) reload();
	});

	const failed = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();

	// liste: si salvano tutte insieme, per codice
	let editOpen = $state(false);
	let draft = $state<{ code: string; name: string; offline: boolean }[]>([]);
	function edit() {
		draft = lists.map((l) => ({ code: l.code, name: l.name, offline: l.allow_offline }));
		if (draft.length === 0) draft.push({ code: '', name: m.checkin_default_list(), offline: true });
		editOpen = true;
	}
	const saveLists = async () => {
		await api(`/spaces/${space!.id}/checkin-lists`, {
			method: 'PUT',
			body: draft.map((l) => ({
				code: l.code || slug(l.name),
				name: l.name,
				allow_offline: l.offline
			})) satisfies Schemas['CheckinListInput'][]
		});
		await reload();
	};

	// check-in dallo sportello
	let desk = $state<Schemas['CheckinList'] | null>(null);
	let code = $state('');
	let result = $state<Schemas['ScanResult'] | null>(null);
	let error = $state<string | null>(null);
	let pending = $state(false);
	let ask = $state<Confirmation | null>(null);
	async function scan(e: SubmitEvent) {
		e.preventDefault();
		error = null;
		pending = true;
		try {
			result = await api<Schemas['ScanResult']>(`/checkin-lists/${desk!.id}/scan`, {
				method: 'POST',
				body: { code } satisfies Schemas['ScanInput']
			});
			code = '';
			await reload();
		} catch (err) {
			error = failed(err);
		} finally {
			pending = false;
		}
	}

	// codici dei volontari
	let accessList = $state<Schemas['CheckinList'] | null>(null);
	let accesses = $state<Schemas['CheckinAccess'][]>([]);
	let newAccess = $state({ label: '', until: '' });
	let created = $state<string | null>(null);
	async function openAccesses(l: Schemas['CheckinList']) {
		accessList = l;
		created = null;
		error = null;
		// fino a stanotte
		newAccess = { label: '', until: `${new Date().toLocaleDateString('sv')}T23:59` };
		accesses = await api<Schemas['CheckinAccess'][]>(`/checkin-lists/${l.id}/accesses`);
	}
	async function addAccess(e: SubmitEvent) {
		e.preventDefault();
		error = null;
		pending = true;
		try {
			const made = await api<Schemas['NewAccess']>(`/checkin-lists/${accessList!.id}/accesses`, {
				method: 'POST',
				body: {
					label: newAccess.label,
					valid_until: new Date(newAccess.until).toISOString()
				} satisfies Schemas['AccessInput']
			});
			created = made.code;
			newAccess.label = '';
			accesses = await api(`/checkin-lists/${accessList!.id}/accesses`);
		} catch (err) {
			error = failed(err);
		} finally {
			pending = false;
		}
	}
	// la conferma e gli errori sono del menu della riga
	async function revoke(id: string) {
		await api(`/checkin-accesses/${id}/revocation`, { method: 'POST' });
		accesses = await api(`/checkin-lists/${accessList!.id}/accesses`);
	}
	type L = Schemas['CheckinList'];
	type A = Schemas['CheckinAccess'];
	const listColumns: Column<L>[] = [
		{ label: m.checkin_list_name(), cell: listName, primary: true },
		{ label: m.checkin_title(), cell: listCount },
		{ label: '', cell: listDup, end: true, has: (l) => !!l.duplicates }
	];
	const accessColumns: Column<A>[] = [
		{ label: m.checkin_access_label(), cell: accessLabel, primary: true },
		{ label: m.checkin_access_until(), cell: accessUntil },
		{ label: m.checkin_expired(), cell: accessState, end: true, has: (a) => !live(a) }
	];
	const live = (a: Schemas['CheckinAccess']) =>
		!a.revoked_at && new Date(a.valid_until) > new Date();
</script>

{#snippet listName(l: L)}
	<span class="flex flex-col">
		<span class="font-medium">{l.name}</span>
		{#if !l.allow_offline}
			<span class="text-muted-foreground">{m.checkin_online_only()}</span>
		{/if}
	</span>
{/snippet}
{#snippet listCount(l: L)}
	<span class="tabular-nums">{m.checkin_passed({ passed: l.passed, expected: l.expected })}</span>
{/snippet}
{#snippet listDup(l: L)}
	<Badge variant="destructive">{m.checkin_duplicates({ count: l.duplicates })}</Badge>
{/snippet}
{#snippet listMenu(l: L)}
	<RowMenu
		name={l.name}
		actions={[
			{
				label: m.checkin_open(),
				onselect: () => ((desk = l), (result = null), (code = ''), (error = null))
			},
			{ label: m.checkin_accesses(), onselect: () => openAccesses(l) }
		]}
	/>
{/snippet}
{#snippet accessLabel(a: A)}{a.label}{/snippet}
{#snippet accessUntil(a: A)}{dateTime(a.valid_until)}{/snippet}
{#snippet accessState()}<Badge variant="outline">{m.checkin_expired()}</Badge>{/snippet}
{#snippet accessMenu(a: A)}
	{#if live(a)}
		<RowMenu
			name={a.label}
			actions={[
				{
					label: m.checkin_revoke(),
					onselect: () =>
						(ask = { title: m.checkin_revoke(), detail: a.label, run: () => revoke(a.id) })
				}
			]}
		/>
	{/if}
{/snippet}

<Dialog.Root open={!!space} onOpenChange={(o) => !o && (space = null)}>
	<Dialog.Content class="sm:max-w-2xl">
		<Dialog.Header>
			<Dialog.Title>{m.checkin_title()} · {space?.name}</Dialog.Title>
			<Dialog.Description>{m.checkin_description()}</Dialog.Description>
		</Dialog.Header>
		<DataTable
			rows={lists}
			key={(l) => l.id}
			name={(l) => l.name}
			label={m.checkin_title()}
			columns={listColumns}
			menu={listMenu}
			empty={{ title: m.checkin_no_lists() }}
		/>
		<Button variant="outline" size="sm" class="justify-self-start" onclick={edit}>
			{m.checkin_edit_lists()}
		</Button>
	</Dialog.Content>
</Dialog.Root>

<FormDialog bind:open={editOpen} title={m.checkin_edit_lists()} onsubmit={saveLists}>
	<Field.FieldGroup>
		{#each draft as l, i (i)}
			<Field.FieldSet>
				<div class="flex gap-2">
					<Input aria-label={m.checkin_list_name()} required bind:value={l.name} />
					<Button
						variant="ghost"
						size="icon"
						aria-label={m.events_remove()}
						onclick={() => draft.splice(i, 1)}
					>
						<XIcon />
					</Button>
				</div>
				<SwitchField
					id="cl-offline-{i}"
					label={m.checkin_allow_offline()}
					bind:checked={l.offline}
				/>
			</Field.FieldSet>
		{/each}
		<Button
			variant="outline"
			size="sm"
			class="self-start"
			onclick={() => draft.push({ code: '', name: '', offline: true })}
		>
			{m.checkin_add_list()}
		</Button>
	</Field.FieldGroup>
</FormDialog>

<Dialog.Root open={!!desk} onOpenChange={(o) => !o && (desk = null)}>
	<Dialog.Content>
		<Dialog.Header>
			<Dialog.Title>{desk?.name}</Dialog.Title>
			<Dialog.Description>{m.checkin_scan_hint()}</Dialog.Description>
		</Dialog.Header>
		<form class="flex gap-2" onsubmit={scan}>
			<Input
				aria-label={m.checkin_ticket_code()}
				class="font-mono uppercase"
				autocomplete="off"
				required
				bind:value={code}
			/>
			<Button type="submit" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.checkin_check()}
			</Button>
		</form>
		{#if error}<ErrorAlert message={error} />{/if}
		{#if result}<ScanResult {result} />{/if}
	</Dialog.Content>
</Dialog.Root>

<Dialog.Root open={!!accessList} onOpenChange={(o) => !o && (accessList = null)}>
	<Dialog.Content>
		<Dialog.Header>
			<Dialog.Title>{m.checkin_accesses()} · {accessList?.name}</Dialog.Title>
			<Dialog.Description>{m.checkin_accesses_hint()}</Dialog.Description>
		</Dialog.Header>
		{#if created}
			<Alert.Root>
				<Alert.Title>{m.checkin_access_created()}</Alert.Title>
				<Alert.Description class="flex flex-col gap-1">
					<span class="font-mono text-lg tracking-widest text-foreground">{created}</span>
					<a class="underline underline-offset-2" target="_blank" href={resolve('/ingresso')}>
						{m.checkin_volunteer_page()}
					</a>
				</Alert.Description>
			</Alert.Root>
		{/if}
		{#if accesses.length}
			<DataTable
				rows={accesses}
				key={(a) => a.id}
				name={(a) => a.label}
				label={m.checkin_accesses()}
				columns={accessColumns}
				menu={accessMenu}
			/>
		{/if}
		<form class="flex flex-col gap-3" onsubmit={addAccess}>
			<div class="grid gap-3 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="acc-label">{m.checkin_access_label()}</Field.FieldLabel>
					<Input id="acc-label" required bind:value={newAccess.label} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="acc-until">{m.checkin_access_until()}</Field.FieldLabel>
					<DateTimePicker id="acc-until" required bind:value={newAccess.until} />
				</Field.Field>
			</div>
			{#if error}<ErrorAlert message={error} />{/if}
			<Button type="submit" class="self-start" disabled={pending}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{m.checkin_access_new()}
			</Button>
		</form>
	</Dialog.Content>
</Dialog.Root>

<ConfirmDialog bind:confirmation={ask} />
