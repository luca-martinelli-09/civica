<script lang="ts">
	import ChevronLeftIcon from '@lucide/svelte/icons/chevron-left';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import { api, UserError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { reload } from '#lib/reload.js';
	import LetterPreview from './letter-preview.svelte';
	import { eachOne, isIssued } from './staff.js';

	/**
	 * L'emissione delle lettere d'incarico, una o più, dopo averle viste in anteprima. In blocco le
	 * lettere già emesse si saltano, salvo spuntare la casella; da sola si riemette con un avviso.
	 */
	let {
		open = $bindable(false),
		engagements = $bindable(),
		ondone
	}: {
		open?: boolean;
		engagements: Schemas['Engagement'][];
		/** Gli incarichi trattati e, fra questi, quelli non riusciti. */
		ondone: (handled: string[], failed: string[]) => void;
	} = $props();

	let again = $state(false);
	let at = $state(0);
	$effect(() => {
		if (open) {
			again = false;
			at = 0;
		}
	});
	const single = $derived(engagements.length === 1);
	const issued = $derived(engagements.filter(isIssued).length);
	const todo = $derived(single || again ? engagements : engagements.filter((e) => !isIssued(e)));
	const index = $derived(Math.min(at, Math.max(todo.length - 1, 0)));
	const shown = $derived(todo[index]);

	async function issue() {
		const handled = engagements.map((e) => e.id);
		const { failed, last } = await eachOne(todo, (e) =>
			api(`/engagements/${e.id}/letter`, { method: 'POST' })
		);
		ondone(
			handled,
			failed.map((e) => e.id)
		);
		if (!failed.length) return;
		const count = todo.length;
		if (count > 1) engagements = failed;
		await reload();
		throw new UserError(
			count > 1 ? m.staff_letters_failed({ count: failed.length, error: last }) : last
		);
	}
</script>

<FormDialog
	bind:open
	wide
	title={single ? m.staff_letter_issue_title() : m.staff_letters_issue_title()}
	description={single
		? engagements[0].person_name
		: m.staff_selected({ count: engagements.length })}
	submitLabel={single
		? m.staff_letter_issue_submit()
		: m.staff_letters_submit({ count: todo.length })}
	doneMessage={single ? m.staff_letter_issued() : m.staff_letters_issued({ count: todo.length })}
	disabled={!todo.length}
	onsubmit={issue}
>
	{#if single && issued}
		<Alert.Root>
			<Alert.Description>{m.staff_letter_again_hint()}</Alert.Description>
		</Alert.Root>
	{:else if issued}
		<Field.Field orientation="horizontal">
			<Checkbox id="letters-again" bind:checked={again} />
			<Field.FieldLabel for="letters-again" class="font-normal">
				{m.staff_letters_again({ count: issued })}
			</Field.FieldLabel>
		</Field.Field>
	{/if}
	{#if shown}
		{#if todo.length > 1}
			<div class="flex items-center justify-between gap-2">
				<Button
					size="icon-sm"
					variant="outline"
					aria-label={m.staff_letter_previous()}
					disabled={index === 0}
					onclick={() => (at = index - 1)}
				>
					<ChevronLeftIcon />
				</Button>
				<span class="text-center text-sm" aria-live="polite">
					<span class="font-medium">{shown.person_name}</span>
					<span class="text-muted-foreground tabular-nums">· {index + 1} / {todo.length}</span>
				</span>
				<Button
					size="icon-sm"
					variant="outline"
					aria-label={m.staff_letter_next()}
					disabled={index === todo.length - 1}
					onclick={() => (at = index + 1)}
				>
					<ChevronRightIcon />
				</Button>
			</div>
		{/if}
		<LetterPreview
			path={`/engagements/${shown.id}/letter/preview`}
			method="POST"
			title={m.issued_preview()}
		/>
	{:else}
		<p class="text-sm text-muted-foreground">{m.staff_letters_none()}</p>
	{/if}
</FormDialog>
