<script lang="ts" module>
	import { today } from '#lib/format.js';
	import type { Schemas } from '#lib/api.js';

	/** Quanto serve alle azioni di un'iscrizione: la riga dell'offerta o il dettaglio. */
	export type ActionTarget = Pick<
		Schemas['Enrollment'],
		'id' | 'person_id' | 'first_name' | 'last_name' | 'status' | 'choice_ids'
	>;
	/** L'azione che sblocca l'iscrizione nel suo stato (Firma, Accetta, Approva…). */
	export type PrimaryAction = { label: string; onselect: () => unknown };
</script>

<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import type { RowAction } from '#lib/components/app/row-menu.svelte';
	import { resolve } from '$app/paths';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import { api, ApiError } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { money } from '#lib/revenue.js';
	import { m } from '#lib/paraglide/messages.js';
	import ChoicePicker from './choice-picker.svelte';
	import { alive } from './enrollments.js';

	/**
	 * Le azioni su un'iscrizione, uguali nella tabella dell'offerta e nella pagina dell'iscrizione:
	 * i dialoghi (ritiro, sospensione, trasferimento, scelte, add-on, firma), gli esiti sopra la
	 * tabella e le voci del menu ⋯ (`actionsOf`) con l'azione che sblocca lo stato (`primaryOf`).
	 */
	let {
		offer,
		options,
		addons = [],
		offers = [],
		onassign
	}: {
		offer: string;
		options: Schemas['OfferOption'][];
		addons?: Schemas['Addon'][];
		/** Offerte verso cui si può trasferire. */
		offers?: Schemas['Offer'][];
		/** Lezioni individuali: insegnante e orario fisso dell'iscrizione. */
		onassign?: (e: ActionTarget) => void;
	} = $props();

	const full = (e: ActionTarget) => `${e.first_name} ${e.last_name}`;
	let error = $state<string | null>(null);

	// modifica delle scelte, anche pagata: supplementi ricalcolati
	let chosen = $state<string[]>([]);
	let changing = $state<ActionTarget | null>(null);
	let changeOpen = $state(false);
	let moved = $state<string | null>(null);
	/** Apre il dialogo delle scelte dell'iscrizione. */
	export function startChange(e: ActionTarget) {
		changing = e;
		chosen = [...e.choice_ids];
		changeOpen = true;
	}
	async function changeChoices() {
		const done = await api<Schemas['Modified']>(`/enrollments/${changing!.id}/choices`, {
			method: 'PUT',
			body: { choices: chosen } satisfies Schemas['ChoicesInput']
		});
		moved = m.choices_changed({
			added: money(done.added_cents),
			removed: money(done.removed_cents)
		});
		if (done.released_cents > 0) {
			moved += ` ${m.transfer_released({ amount: money(done.released_cents) })}`;
		}
	}

	// ritiro, con l'anteprima di cosa fa alla data scelta
	let withdrawing = $state<ActionTarget | null>(null);
	let withdrawOpen = $state(false);
	let reason = $state('');
	let effectiveOn = $state('');
	let released = $state<{ cents: number; person: string } | null>(null);
	let withdrawPreview = $state<Schemas['WithdrawalPreview'] | null>(null);
	let previewError = $state<string | null>(null);
	$effect(() => {
		const id = withdrawOpen ? withdrawing?.id : null;
		const on = effectiveOn;
		withdrawPreview = null;
		previewError = null;
		if (!id) return;
		api<Schemas['WithdrawalPreview']>(
			`/enrollments/${id}/withdrawal-preview${on ? `?effective_on=${on}` : ''}`
		)
			.then((p) => (withdrawPreview = p))
			.catch((e) => (previewError = e instanceof ApiError ? e.message : m.error_internal()));
	});
	// add-on dell'iscrizione ritirata, da ritirare insieme se la segreteria conferma
	let orphans = $state<{ ids: string[]; reason: string } | null>(null);
	async function withdraw() {
		const done = await api<Schemas['WithdrawOutcome']>(
			`/enrollments/${withdrawing!.id}/withdrawal`,
			{
				method: 'POST',
				body: { reason, effective_on: effectiveOn || null } satisfies Schemas['Withdrawal']
			}
		);
		orphans = done.addons.length ? { ids: done.addons, reason } : null;
		released = done.released_cents
			? { cents: done.released_cents, person: withdrawing!.person_id }
			: null;
	}
	let confirmation = $state<Confirmation | null>(null);
	const withdrawOrphans = () =>
		(confirmation = {
			title: m.addons_withdraw_too(),
			detail: m.addons_orphans({ count: orphans!.ids.length }),
			run: async () => {
				for (const id of orphans!.ids) {
					await api(`/enrollments/${id}/withdrawal`, {
						method: 'POST',
						body: { reason: orphans!.reason } satisfies Schemas['Withdrawal']
					});
				}
				orphans = null;
			}
		});

	// trasferimento a un'altra offerta: gli addebiti seguono, la differenza va sulle rate non pagate
	let moving = $state<ActionTarget | null>(null);
	let moveOpen = $state(false);
	let moveForm = $state({ offer: '', on: '' });
	const targets = $derived(offers.filter((o) => o.id !== offer && o.status === 'published'));
	async function move() {
		const done = await api<Schemas['TransferOutcome']>(`/enrollments/${moving!.id}/transfer`, {
			method: 'POST',
			body: {
				offer_id: moveForm.offer,
				effective_on: moveForm.on || null
			} satisfies Schemas['TransferInput']
		});
		moved = m.transfer_done({
			name: targets.find((o) => o.id === moveForm.offer)?.name ?? '',
			difference: money(done.difference_cents)
		});
		if (done.released_cents > 0) {
			moved += ` ${m.transfer_released({ amount: money(done.released_cents) })}`;
		}
	}

	// sospensione: rate spostate, ridotte o dovute secondo la politica; ripresa alla data di fine
	let pausing = $state<ActionTarget | null>(null);
	let pauseOpen = $state(false);
	let pauseForm = $state({ from: '', to: '', reason: '', effect: '' });
	const pause = () =>
		api(`/enrollments/${pausing!.id}/suspension`, {
			method: 'POST',
			body: {
				starts_on: pauseForm.from,
				ends_on: pauseForm.to || null,
				reason: pauseForm.reason,
				effect: pauseForm.effect || null
			} satisfies Schemas['SuspensionInput']
		});
	function startPause(e: ActionTarget) {
		pausing = e;
		pauseForm = {
			from: today(),
			to: today(60),
			reason: '',
			effect: ''
		};
		pauseOpen = true;
	}

	// add-on per un iscritto: stessa persona, iscrizione principale questa
	let addonFor = $state<ActionTarget | null>(null);
	let addonOpen = $state(false);
	let addonOffer = $state('');
	const addAddon = () =>
		api(`/offers/${addonOffer}/enrollments`, {
			method: 'POST',
			body: {
				person_id: addonFor!.person_id,
				parent_enrollment_id: addonFor!.id,
				channel: 'desk'
			} satisfies Schemas['EnrollInput']
		});

	// firma di un tutore
	let signing = $state<ActionTarget | null>(null);
	let signOpen = $state(false);
	let guardians = $state<Schemas['FamilyLink'][]>([]);
	let signature = $state({ guardian: '', declaration: false });
	async function startSigning(e: ActionTarget) {
		error = null;
		try {
			const family = await api<Schemas['Family']>(`/persons/${e.person_id}/family`);
			guardians = family.guardians.filter(
				(g) => g.can_sign && (!g.valid_to || g.valid_to >= today())
			);
		} catch (err) {
			error = err instanceof ApiError ? err.message : m.error_internal();
			return;
		}
		signing = e;
		signature = { guardian: guardians[0]?.person_id ?? '', declaration: false };
		signOpen = true;
	}
	const sign = () =>
		api(`/enrollments/${signing!.id}/signatures`, {
			method: 'POST',
			body: {
				guardian_id: signature.guardian,
				declaration: guardians.length > 1 && signature.declaration
			} satisfies Schemas['SignatureInput']
		});

	const confirmStep = (e: ActionTarget, action: string, path: string) =>
		(confirmation = {
			title: action,
			detail: full(e),
			action,
			run: () => api(`/enrollments/${e.id}/${path}`, { method: 'POST' })
		});

	/** L'azione che sblocca l'iscrizione nel suo stato, da mostrare come pulsante. */
	export function primaryOf(e: ActionTarget): PrimaryAction | null {
		switch (e.status) {
			case 'pending_signature':
				return { label: m.signatures_sign(), onselect: () => startSigning(e) };
			case 'place_offered':
				return {
					label: m.enrollments_accept(),
					onselect: () => confirmStep(e, m.enrollments_accept(), 'acceptance')
				};
			case 'pending_approval':
				return {
					label: m.enrollments_approve(),
					onselect: () => confirmStep(e, m.enrollments_approve(), 'approval')
				};
			case 'waitlisted':
				return {
					label: m.enrollments_assign(),
					onselect: () => confirmStep(e, m.enrollments_assign(), 'acceptance')
				};
			case 'suspended':
				return {
					label: m.suspension_resume(),
					onselect: () => confirmStep(e, m.suspension_resume(), 'resume')
				};
			default:
				return null;
		}
	}

	const when = (c: unknown, a: RowAction): RowAction[] => (c ? [a] : []);
	/** Le voci del menu ⋯ dell'iscrizione (senza quella di `primaryOf`, che sta nel pulsante). */
	export function actionsOf(e: ActionTarget): RowAction[] {
		const s = e.status;
		const live = alive(s);
		return [
			...when(addons.length && live && s !== 'waitlisted', {
				label: m.addons_add(),
				onselect: () => ((addonFor = e), (addonOffer = addons[0].offer_id), (addonOpen = true))
			}),
			...when(targets.length && live && !['waitlisted', 'place_offered'].includes(s), {
				label: m.transfer_action(),
				onselect: () => (
					(moving = e),
					(moveForm = { offer: targets[0].id, on: today() }),
					(moveOpen = true)
				)
			}),
			...when(options.length && live && s !== 'waitlisted', {
				label: m.choices_change(),
				onselect: () => startChange(e)
			}),
			...when(onassign && ['active', 'trial'].includes(s), {
				label: m.assignment_action(),
				onselect: () => onassign?.(e)
			}),
			...when(
				['active', 'pending_approval', 'pending_signature', 'pending_payment', 'trial'].includes(s),
				{ label: m.suspension_action(), onselect: () => startPause(e) }
			),
			...when(live, {
				label: m.enrollments_withdraw(),
				onselect: () => (
					(withdrawing = e),
					(reason = ''),
					(effectiveOn = today()),
					(withdrawOpen = true)
				)
			})
		];
	}
</script>

{#if error}<ErrorAlert message={error} />{/if}
{#if released}
	<Alert.Root>
		<CircleCheckIcon />
		<Alert.Title>{m.enrollments_released({ amount: money(released.cents) })}</Alert.Title>
		<Alert.Description>
			<a class="underline" href={resolve('/(app)/persone/[id]', { id: released.person })}>
				{m.enrollments_released_link()}
			</a>
		</Alert.Description>
	</Alert.Root>
{/if}
{#if moved}
	<Alert.Root>
		<CircleCheckIcon />
		<Alert.Title>{moved}</Alert.Title>
	</Alert.Root>
{/if}
{#if orphans}
	<Alert.Root>
		<Alert.Title>{m.addons_orphans({ count: orphans.ids.length })}</Alert.Title>
		<Alert.Description>
			<div class="flex gap-2 pt-1">
				<Button size="sm" variant="destructive" onclick={withdrawOrphans}>
					{m.addons_withdraw_too()}
				</Button>
				<Button size="sm" variant="ghost" onclick={() => (orphans = null)}>
					{m.addons_keep()}
				</Button>
			</div>
		</Alert.Description>
	</Alert.Root>
{/if}

<FormDialog
	bind:open={changeOpen}
	title={changing ? m.choices_change_title({ name: full(changing) }) : ''}
	onsubmit={changeChoices}
>
	<Field.FieldGroup>
		<ChoicePicker prefix="change" {options} bind:chosen />
		<Field.FieldDescription>{m.choices_change_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={withdrawOpen}
	title={withdrawing ? m.enrollments_withdraw_title({ name: full(withdrawing) }) : ''}
	destructive
	onsubmit={withdraw}
>
	<Field.Field>
		<Field.FieldLabel for="withdraw-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="withdraw-reason" required bind:value={reason} />
	</Field.Field>
	<Field.Field>
		<Field.FieldLabel for="withdraw-on">{m.enrollments_effective_on()}</Field.FieldLabel>
		<DatePicker id="withdraw-on" required bind:value={effectiveOn} />
		<Field.FieldDescription>{m.enrollments_effective_hint()}</Field.FieldDescription>
	</Field.Field>
	{#if previewError}<ErrorAlert message={previewError} />{/if}
	{#if withdrawPreview && (withdrawPreview.paid_cents || withdrawPreview.cancelled_cents)}
		<p class="text-sm text-muted-foreground">
			{m.withdraw_preview({
				paid: money(withdrawPreview.paid_cents),
				released: money(withdrawPreview.released_cents),
				cancelled: money(withdrawPreview.cancelled_cents)
			})}
			{#if withdrawPreview.pro_rata_cents != null}
				{m.withdraw_pro_rata({ amount: money(withdrawPreview.pro_rata_cents) })}
			{/if}
		</p>
	{/if}
</FormDialog>

<FormDialog
	bind:open={pauseOpen}
	title={pausing ? m.suspension_title({ name: full(pausing) }) : ''}
	submitLabel={m.suspension_action()}
	onsubmit={pause}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="pause-from">{m.groups_from()}</Field.FieldLabel>
				<DatePicker id="pause-from" required bind:value={pauseForm.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pause-to">{m.ms_rule_to()}</Field.FieldLabel>
				<DatePicker id="pause-to" bind:value={pauseForm.to} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="pause-reason">{m.enrollments_reason()}</Field.FieldLabel>
			<Input
				id="pause-reason"
				required
				placeholder={m.suspension_reason_hint()}
				bind:value={pauseForm.reason}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pause-effect">{m.suspension_effect()}</Field.FieldLabel>
			<Choice
				id="pause-effect"
				items={[
					{ value: '', label: m.suspension_effect_policy() },
					{ value: 'shift', label: m.suspension_effect_shift() },
					{ value: 'reduce', label: m.suspension_effect_reduce() },
					{ value: 'due', label: m.suspension_effect_due() }
				]}
				bind:value={pauseForm.effect}
			/>
			<Field.FieldDescription>{m.suspension_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={moveOpen}
	title={moving ? m.transfer_title({ name: full(moving) }) : ''}
	submitLabel={m.transfer_action()}
	onsubmit={move}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="move-offer">{m.transfer_to()}</Field.FieldLabel>
			<Choice
				id="move-offer"
				items={targets.map((o) => ({ value: o.id, label: o.name }))}
				bind:value={moveForm.offer}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="move-on">{m.enrollments_effective_on()}</Field.FieldLabel>
			<DatePicker id="move-on" required bind:value={moveForm.on} />
			<Field.FieldDescription>{m.transfer_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={addonOpen}
	title={addonFor ? m.addons_for({ name: full(addonFor) }) : ''}
	submitLabel={m.enrollments_new()}
	onsubmit={addAddon}
>
	<Field.Field>
		<Field.FieldLabel for="addon-offer">{m.addons_title()}</Field.FieldLabel>
		<Choice
			id="addon-offer"
			items={addons.map((a) => ({ value: a.offer_id, label: a.name }))}
			bind:value={addonOffer}
		/>
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={signOpen}
	title={signing ? m.signatures_title({ name: full(signing) }) : ''}
	submitLabel={m.signatures_sign()}
	onsubmit={sign}
>
	{#if guardians.length === 0}
		<EmptyState compact title={m.signatures_none()} />
	{:else}
		<Field.FieldGroup>
			<Field.Field>
				<Field.FieldLabel for="sign-guardian">{m.signatures_guardian()}</Field.FieldLabel>
				<Choice
					id="sign-guardian"
					items={guardians.map((g) => ({
						value: g.person_id,
						label: `${g.first_name} ${g.last_name}`
					}))}
					bind:value={signature.guardian}
				/>
			</Field.Field>
			{#if guardians.length > 1}<Field.Field orientation="horizontal">
					<Checkbox
						id="sign-declaration"
						checked={signature.declaration}
						onCheckedChange={(v) => (signature.declaration = v)}
					/>
					<Field.FieldLabel for="sign-declaration" class="font-normal">
						{m.signatures_declaration()}
					</Field.FieldLabel>
				</Field.Field>{/if}
		</Field.FieldGroup>
	{/if}
</FormDialog>

<ConfirmDialog bind:confirmation />
