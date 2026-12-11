<script lang="ts" module>
	/** Una riga scelta per un'azione massiva; `skip` dice perché non si può fare. */
	export type BulkItem = { key: string; label: string; skip?: string };
</script>

<script lang="ts">
	import CheckIcon from '@lucide/svelte/icons/check';
	import XIcon from '@lucide/svelte/icons/x';
	import { invalidateAll } from '$app/navigation';
	import { ApiError } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Snippet } from 'svelte';

	/**
	 * Un'azione su più righe: prima il riepilogo (quante si fanno, quante si saltano e perché),
	 * poi le chiamate una per volta, e alla fine l'esito di ogni riga.
	 */
	let {
		open = $bindable(false),
		title,
		actionLabel,
		destructive = false,
		items,
		reason = false,
		notes = [],
		input,
		run,
		ondone
	}: {
		open?: boolean;
		title: string;
		actionLabel: string;
		destructive?: boolean;
		items: BulkItem[];
		/** Chiede un motivo, passato a ogni chiamata. */
		reason?: boolean;
		/** Cosa succederà, in righe (abbinati in banca che si scollegano, documenti che restano…). */
		notes?: string[];
		/** Il valore da dare a tutte le righe (un conto, una data…), chiesto prima di partire. */
		input?: Snippet;
		/** Una riga; se restituisce un testo, è la nota del suo esito. */
		run: (key: string, reason: string) => Promise<unknown>;
		ondone?: () => void;
	} = $props();

	type Outcome = { label: string; ok: boolean; message?: string };
	let phase = $state<'confirm' | 'running' | 'done'>('confirm');
	let why = $state('');
	let outcomes = $state<Outcome[]>([]);
	const todo = $derived(items.filter((i) => !i.skip));
	const skipped = $derived(items.filter((i) => i.skip));

	$effect(() => {
		if (open) {
			phase = 'confirm';
			why = '';
			outcomes = [];
		}
	});

	const message = (e: unknown) =>
		e instanceof ApiError ? [e.message, e.detail].filter(Boolean).join(' · ') : m.error_internal();

	async function start(event: SubmitEvent) {
		event.preventDefault();
		phase = 'running';
		for (const item of todo) {
			try {
				const note = await run(item.key, why);
				outcomes.push({
					label: item.label,
					ok: true,
					message: typeof note === 'string' ? note : undefined
				});
			} catch (e) {
				outcomes.push({ label: item.label, ok: false, message: message(e) });
			}
		}
		for (const item of skipped) outcomes.push({ label: item.label, ok: false, message: item.skip });
		phase = 'done';
		ondone?.();
		await invalidateAll();
	}
	const done = $derived(outcomes.filter((o) => o.ok).length);
</script>

<Dialog.Root bind:open>
	<Dialog.Content class="max-h-[90svh] overflow-y-auto sm:max-w-lg">
		<form class="flex flex-col gap-4" onsubmit={start}>
			<Dialog.Header>
				<Dialog.Title>{title}</Dialog.Title>
				<Dialog.Description>
					{#if phase === 'done'}
						{m.bulk_result({ done, failed: outcomes.length - done })}
					{:else}
						{m.bulk_summary({ count: todo.length, skipped: skipped.length })}
					{/if}
				</Dialog.Description>
			</Dialog.Header>

			{#if phase === 'confirm'}
				{#if notes.length && todo.length}
					<ul class="flex list-disc flex-col gap-1 pl-5 text-sm">
						{#each notes as note (note)}<li>{note}</li>{/each}
					</ul>
				{/if}
				{#if input && todo.length}{@render input()}{/if}
				{#if skipped.length}
					<div class="flex flex-col gap-1 text-sm">
						<p class="font-medium">{m.bulk_skipped()}</p>
						<ul class="flex max-h-40 flex-col gap-1 overflow-y-auto text-muted-foreground">
							{#each skipped as s (s.key)}<li>{s.label}: {s.skip}</li>{/each}
						</ul>
					</div>
				{/if}
				{#if reason && todo.length}
					<Field.Field>
						<Field.FieldLabel for="bulk-reason">{m.enrollments_reason()}</Field.FieldLabel>
						<Input id="bulk-reason" required bind:value={why} />
					</Field.Field>
				{/if}
			{:else}
				<ul class="flex max-h-72 flex-col divide-y overflow-y-auto rounded-md border text-sm">
					{#each outcomes as o, i (i)}
						<li class="flex items-start gap-2 px-2 py-1.5">
							{#if o.ok}<CheckIcon class="mt-0.5 size-4 text-primary" aria-label={m.done()} />
							{:else}<XIcon
									class="mt-0.5 size-4 text-destructive"
									aria-label={m.bulk_failed()}
								/>{/if}
							<span class="min-w-0 flex-1">
								{o.label}
								{#if o.message}<span class="block text-xs text-muted-foreground">{o.message}</span
									>{/if}
							</span>
						</li>
					{/each}
					{#if phase === 'running'}
						<li class="flex items-center gap-2 px-2 py-1.5 text-muted-foreground">
							<Spinner />{m.bulk_running({ done: outcomes.length, count: todo.length })}
						</li>
					{/if}
				</ul>
			{/if}

			<Dialog.Footer>
				{#if phase === 'confirm'}
					<Button variant="ghost" onclick={() => (open = false)}>{m.cancel()}</Button>
					<Button
						type="submit"
						variant={destructive ? 'destructive' : 'default'}
						disabled={todo.length === 0}>{actionLabel}</Button
					>
				{:else}
					<Button disabled={phase === 'running'} onclick={() => (open = false)}>{m.close()}</Button>
				{/if}
			</Dialog.Footer>
		</form>
	</Dialog.Content>
</Dialog.Root>
