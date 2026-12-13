<script lang="ts">
	import { today as todayIso } from '#lib/format.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import UserPlusIcon from '@lucide/svelte/icons/user-plus';
	import MailPlusIcon from '@lucide/svelte/icons/mail-plus';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Dal portale la famiglia aggiunge i figli e invita l'altro genitore. */
	let { family }: { family: Schemas['PortalPerson'][] } = $props();

	const wards = $derived(family.filter((p) => p.relation === 'ward'));
	const today = todayIso();

	let childOpen = $state(false);
	let child = $state({ first_name: '', last_name: '', birth_date: '', tax_code: '' });
	let inviteOpen = $state(false);
	let invite = $state({ ward: '', first_name: '', last_name: '', email: '' });

	function openChild() {
		const me = family.find((p) => p.relation === 'self');
		child = { first_name: '', last_name: me?.last_name ?? '', birth_date: '', tax_code: '' };
		childOpen = true;
	}
	function openInvite() {
		invite = { ward: wards[0]?.id ?? '', first_name: '', last_name: '', email: '' };
		inviteOpen = true;
	}

	const addChild = () =>
		api('/portal/children', {
			method: 'POST',
			body: {
				first_name: child.first_name,
				last_name: child.last_name,
				birth_date: child.birth_date,
				tax_code: child.tax_code.trim() || null
			} satisfies Schemas['NewChild']
		});
	const sendInvite = () =>
		api(`/portal/people/${invite.ward}/guardians`, {
			method: 'POST',
			body: {
				first_name: invite.first_name,
				last_name: invite.last_name,
				email: invite.email
			} satisfies Schemas['CoGuardianInput']
		});
</script>

<div class="flex flex-wrap gap-2 px-4 py-3">
	<Button variant="outline" size="sm" onclick={openChild}>
		<UserPlusIcon data-icon="inline-start" />
		{m.family_portal_add_child()}
	</Button>
	{#if wards.length}
		<Button variant="outline" size="sm" onclick={openInvite}>
			<MailPlusIcon data-icon="inline-start" />
			{m.family_portal_invite()}
		</Button>
	{/if}
</div>

<FormDialog
	bind:open={childOpen}
	title={m.family_portal_add_child()}
	description={m.family_portal_add_child_hint()}
	onsubmit={addChild}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="ch-first">{m.pform_first_name()}</Field.FieldLabel>
				<Input id="ch-first" required bind:value={child.first_name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ch-last">{m.pform_last_name()}</Field.FieldLabel>
				<Input id="ch-last" required bind:value={child.last_name} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="ch-born">{m.person_birth_date()}</Field.FieldLabel>
			<DatePicker birth id="ch-born" required max={today} bind:value={child.birth_date} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="ch-cf">{m.family_portal_tax_code()}</Field.FieldLabel>
			<Input id="ch-cf" class="uppercase" maxlength={16} bind:value={child.tax_code} />
			<Field.FieldDescription>{m.family_portal_tax_code_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={inviteOpen}
	title={m.family_portal_invite()}
	description={m.family_portal_invite_hint()}
	submitLabel={m.family_portal_invite_send()}
	onsubmit={sendInvite}
>
	<Field.FieldGroup>
		{#if wards.length > 1}
			<Field.Field>
				<Field.FieldLabel for="inv-ward">{m.family_portal_invite_for()}</Field.FieldLabel>
				<Choice
					id="inv-ward"
					items={wards.map((w) => ({ value: w.id, label: `${w.first_name} ${w.last_name}` }))}
					bind:value={invite.ward}
				/>
			</Field.Field>
		{/if}
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="inv-first">{m.pform_first_name()}</Field.FieldLabel>
				<Input id="inv-first" required bind:value={invite.first_name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="inv-last">{m.pform_last_name()}</Field.FieldLabel>
				<Input id="inv-last" required bind:value={invite.last_name} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="inv-email">{m.login_email()}</Field.FieldLabel>
			<Input id="inv-email" type="email" required bind:value={invite.email} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
