<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import UserPlusIcon from '@lucide/svelte/icons/user-plus';
	import { api, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import type { PageProps } from './$types';

	/** Gli operatori: invito, modifica, sospensione, verifica in due passaggi, eliminazione. */
	let { data }: PageProps = $props();
	type Row = Schemas['PlatformOperator'];

	const statuses: Record<string, { label: () => string; tone: 'success' | 'warning' | 'muted' }> = {
		active: { label: m.console_status_active, tone: 'success' },
		invited: { label: m.console_invited, tone: 'warning' },
		inactive: { label: m.console_status_inactive, tone: 'muted' }
	};

	let confirmation = $state<Confirmation | null>(null);
	// il modulo serve per l'invito (editing null) e per la modifica
	let open = $state(false);
	let editing = $state<Row | null>(null);
	let form = $state<Schemas['OperatorInput']>({ name: '', email: '' });
	function edit(o: Row | null) {
		editing = o;
		form = { name: o?.name ?? '', email: o?.email ?? '' };
		open = true;
	}
	async function save() {
		if (editing) await api(`/platform/operators/${editing.id}`, { method: 'PUT', body: form });
		else {
			await api('/platform/operators', { method: 'POST', body: form });
			toast(m.console_invite_sent({ email: form.email }));
		}
	}
	const act = (
		o: Row,
		action: string,
		path: string,
		done: string,
		body?: unknown,
		detail = o.name
	) =>
		(confirmation = {
			title: action,
			detail,
			action,
			done,
			run: async () => {
				await api(`/platform/operators/${o.id}${path}`, { method: 'POST', body });
				await invalidateAll();
			}
		});
	const resetTwoFactor = (o: Row) =>
		(confirmation = {
			title: m.console_reset_2fa_title({ name: o.name }),
			detail: m.console_reset_2fa_hint(),
			run: async () => {
				await api(`/platform/operators/${o.id}/2fa-reset`, { method: 'POST' });
				await invalidateAll();
			}
		});
	const actions = (o: Row) => [
		{ label: m.console_edit(), onselect: () => edit(o) },
		...(o.status === 'invited'
			? [
					{
						label: m.console_reinvite(),
						onselect: () =>
							act(
								o,
								m.console_reinvite(),
								'/invitation',
								m.console_invite_sent({ email: o.email }),
								undefined,
								m.confirm_sends_email({ email: o.email })
							)
					}
				]
			: []),
		o.status === 'inactive'
			? {
					label: m.console_activate(),
					onselect: () =>
						act(o, m.console_activate(), '/status', m.console_activated(), { active: true })
				}
			: {
					label: m.console_deactivate(),
					onselect: () =>
						act(o, m.console_deactivate(), '/status', m.console_deactivated(), { active: false })
				},
		...(o.two_factor ? [{ label: m.console_reset_2fa(), onselect: () => resetTwoFactor(o) }] : [])
	];
</script>

<svelte:head><title>{m.console_nav_operators()} · {m.console_title()}</title></svelte:head>

{#snippet nameCell(o: Row)}
	<span class="block font-medium">
		{o.name}
		{#if o.me}<span class="text-xs font-normal text-muted-foreground">· {m.console_you()}</span
			>{/if}
	</span>
	<span class="block text-xs break-all text-muted-foreground">{o.email}</span>
{/snippet}
{#snippet twoFactorCell(o: Row)}
	{#if o.two_factor}<Chip tone="success">{m.console_2fa_on()}</Chip>
	{:else}<Chip tone="muted">{m.console_2fa_off()}</Chip>{/if}
{/snippet}
{#snippet lastCell(o: Row)}
	<span class="tabular-nums">{o.last_login_at ? dateTime(o.last_login_at) : '—'}</span>
{/snippet}
{#snippet statusCell(o: Row)}
	{@const s = statuses[o.status]}
	<Chip tone={s?.tone ?? 'muted'}>{s?.label() ?? o.status}</Chip>
{/snippet}
{#snippet rowMenu(o: Row)}
	<!-- su se stessi niente: il proprio profilo si cambia dalla pagina Profilo -->
	{#if !o.me}
		<RowMenu
			name={o.name}
			actions={actions(o)}
			remove={{
				run: () => api(`/platform/operators/${o.id}`, { method: 'DELETE' }),
				hint: m.console_operator_delete_hint()
			}}
		/>
	{/if}
{/snippet}

<PageHeader
	title={m.console_nav_operators()}
	count={data.operators.length}
	description={m.console_operators_description()}
>
	<Button onclick={() => edit(null)}>
		<UserPlusIcon data-icon="inline-start" />
		{m.console_invite_operator()}
	</Button>
</PageHeader>

<DataTable
	rows={data.operators}
	key={(o) => o.id}
	label={m.console_nav_operators()}
	name={(o) => o.name}
	menu={rowMenu}
	muted={(o) => o.status === 'inactive'}
	columns={[
		{ label: m.console_operator(), cell: nameCell, primary: true },
		{ label: m.console_2fa(), cell: twoFactorCell },
		{ label: m.console_last_access(), cell: lastCell, from: 'lg' },
		{ label: m.console_status(), cell: statusCell, end: true }
	] satisfies Column<Row>[]}
/>
<p class="text-sm text-muted-foreground">
	{m.console_operators_self_hint()}
	<a class="underline underline-offset-4" href={resolve('/console/(area)/profilo')}
		>{m.console_profile()}</a
	>.
</p>

<ConfirmDialog bind:confirmation />
<FormDialog
	bind:open
	title={editing ? m.console_edit_operator() : m.console_invite_operator()}
	description={editing ? undefined : m.console_invite_hint()}
	submitLabel={editing ? m.save() : m.console_send_invite()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="op-name">{m.console_operator_name()}</Field.FieldLabel>
			<Input id="op-name" name="name" required maxlength={200} bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="op-email">{m.login_email()}</Field.FieldLabel>
			<Input id="op-email" name="email" type="email" required bind:value={form.email} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
