<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import MailIcon from '@lucide/svelte/icons/mail';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { reachHint } from '#lib/permissions.js';

	let { person, access }: { person: Schemas['Person']; access: Schemas['Access'] } = $props();

	let open = $state(false);
	let roles = $state<Schemas['Roles'] | null>(null);
	let error = $state<string | null>(null);
	let invited = $state(false);
	let form = $state({
		role_id: '',
		scope: '',
		valid_from: '',
		valid_to: '',
		note: ''
	});
	// la sezione o il gruppo si scelgono solo per i ruoli limitati a una sezione o a un gruppo
	const reach = $derived(roles?.roles.find((r) => r.id === form.role_id)?.reach ?? 'all');
	const scopes = $derived((roles?.scopes ?? []).filter((s) => s.kind === reach));

	const statusLabel: Record<string, () => string> = {
		invited: m.access_invited,
		active: m.access_active,
		disabled: m.access_disabled
	};
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	async function act(action: () => Promise<unknown>) {
		error = null;
		try {
			await action();
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	const invite = () =>
		act(async () => {
			await api('/accounts/invitations', {
				method: 'POST',
				body: { person_id: person.id } satisfies Schemas['InvitationRequest']
			});
			invited = true;
		});

	async function openAssign() {
		error = null;
		try {
			roles ??= await api<Schemas['Roles']>('/roles');
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			return;
		}
		form = {
			role_id: roles.roles[0]?.id ?? '',
			scope: '',
			valid_from: '',
			valid_to: '',
			note: ''
		};
		open = true;
	}

	function assign() {
		const scope = scopes.some((s) => s.id === form.scope) ? form.scope : null;
		return api('/role-assignments', {
			method: 'POST',
			body: {
				account_id: access.account?.id ?? '',
				role_id: form.role_id,
				section_id: reach === 'section' ? scope : null,
				standing_group_id: reach === 'group' ? scope : null,
				valid_from: form.valid_from || null,
				valid_to: form.valid_to || null,
				note: form.note || null
			} satisfies Schemas['NewAssignment']
		});
	}

	const end = (id: string) => act(() => api(`/role-assignments/${id}/end`, { method: 'POST' }));
</script>

<Card.Root id="accessi">
	<Card.Header>
		<Card.Title><h2>{m.access_title()}</h2></Card.Title>
		<Card.Description>
			{#if access.account}
				{access.account.email} · {statusLabel[access.account.status]?.() ?? access.account.status}
			{:else}
				{m.access_none()}
			{/if}
		</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-3">
		{#if error}<ErrorAlert message={error} />{/if}
		{#if invited}<p class="text-sm">{m.access_invite_sent()}</p>{/if}
		{#if access.assignments.length > 0}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each access.assignments as a (a.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!a.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{a.role_name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								{#if a.scope_name}<Badge variant="secondary">{a.scope_name}</Badge>{/if}
								<span>
									{a.valid_to
										? m.access_period({ from: date(a.valid_from), to: date(a.valid_to) })
										: m.access_since({ from: date(a.valid_from) })}
								</span>
								{#if a.note}<span>· {a.note}</span>{/if}
							</div>
						</div>
						{#if a.active}
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.access_remove({ role: a.role_name })}
								onclick={() => end(a.id)}
							>
								<XIcon />
							</Button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
	<Card.Footer class="flex flex-wrap gap-2">
		{#if access.account}
			<Button variant="outline" onclick={openAssign}>
				<PlusIcon data-icon="inline-start" />
				{m.access_assign()}
			</Button>
		{/if}
		{#if access.account?.status !== 'active'}
			<Button variant="outline" disabled={!person.email} onclick={invite}>
				<MailIcon data-icon="inline-start" />
				{access.account ? m.access_reinvite() : m.access_invite()}
			</Button>
			{#if !person.email}
				<p class="w-full text-sm text-muted-foreground">{m.access_needs_email()}</p>
			{/if}
		{/if}
	</Card.Footer>
</Card.Root>

<FormDialog
	bind:open
	title={m.access_assign()}
	description={`${person.first_name} ${person.last_name}`}
	onsubmit={assign}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="assign-role">{m.access_role()}</Field.FieldLabel>
			<Choice
				id="assign-role"
				items={(roles?.roles ?? []).map((r) => ({ value: r.id, label: r.name }))}
				bind:value={form.role_id}
			/>
		</Field.Field>
		{#if reach === 'section' || reach === 'group'}
			<Field.Field>
				<Field.FieldLabel for="assign-scope">
					{reach === 'section' ? m.role_reach_which_section() : m.role_reach_which_group()}
				</Field.FieldLabel>
				<Choice
					id="assign-scope"
					items={scopes.map((s) => ({ value: s.id, label: s.name }))}
					bind:value={form.scope}
				/>
			</Field.Field>
		{:else}
			<Field.FieldDescription>{reachHint[reach]?.()}</Field.FieldDescription>
		{/if}
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="assign-from">{m.season_starts()}</Field.FieldLabel>
				<DatePicker id="assign-from" bind:value={form.valid_from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="assign-to">{m.season_ends()}</Field.FieldLabel>
				<DatePicker id="assign-to" bind:value={form.valid_to} />
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.access_delegation_hint()}</Field.FieldDescription>
		<Field.Field>
			<Field.FieldLabel for="assign-note">{m.access_note()}</Field.FieldLabel>
			<Input id="assign-note" placeholder={m.access_note_placeholder()} bind:value={form.note} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
