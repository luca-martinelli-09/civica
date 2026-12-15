<script lang="ts">
	import XIcon from '@lucide/svelte/icons/x';
	import { m } from '#lib/paraglide/messages.js';
	import { addTags } from '#lib/tags.js';

	/**
	 * I tag come chip dentro il campo, ognuna con la × per toglierla. Una chip nasce con Invio, con
	 * la virgola, uscendo dal campo o incollando testo separato da virgole; Backspace sul campo
	 * vuoto toglie l'ultima, ← porta sulle chip (← → fra loro, Canc o Backspace la tolgono). Puliti
	 * come li salva l'API (minuscolo, senza doppioni); i suggerimenti sono i tag già usati.
	 */
	let {
		value = $bindable([]),
		id,
		suggestions = [],
		placeholder = m.tags_placeholder(),
		'aria-describedby': describedBy
	}: {
		value?: string[];
		/** Del campo, per `Field.FieldLabel for=`. */
		id: string;
		suggestions?: string[];
		placeholder?: string;
		'aria-describedby'?: string;
	} = $props();

	let text = $state('');
	let announcement = $state('');
	let input = $state<HTMLInputElement>();
	let chips = $state<HTMLButtonElement[]>([]);
	const offered = $derived(suggestions.filter((s) => !value.includes(s)));

	function commit(raw = text) {
		const next = addTags(value, raw);
		const added = next.slice(value.length);
		text = '';
		if (!added.length) return;
		value = next;
		announcement = m.tags_added({ tags: added.join(', ') });
	}
	function remove(i: number, focusAfter = false) {
		const tag = value[i];
		value = value.filter((_, j) => j !== i);
		announcement = m.tags_removed({ tag });
		if (!focusAfter) return;
		// il fuoco resta sulle chip (la precedente), o torna al campo se non ce ne sono più
		queueMicrotask(() => (value.length ? chips[Math.max(0, i - 1)]?.focus() : input?.focus()));
	}
	function onInputKey(e: KeyboardEvent) {
		if (e.key === 'Enter' || e.key === ',') {
			if (!text.trim()) return;
			e.preventDefault();
			commit();
		} else if (e.key === 'Backspace' && !text && value.length) {
			remove(value.length - 1);
		} else if (e.key === 'ArrowLeft' && !text && value.length) {
			e.preventDefault();
			chips[value.length - 1]?.focus();
		}
	}
	function onChipKey(e: KeyboardEvent, i: number) {
		if (e.key === 'ArrowLeft') chips[Math.max(0, i - 1)]?.focus();
		else if (e.key === 'ArrowRight') (i + 1 < value.length ? chips[i + 1] : input)?.focus();
		else if (e.key === 'Backspace' || e.key === 'Delete') remove(i, true);
		else return;
		e.preventDefault();
	}
	function onInput() {
		// incollato o scelto dai suggerimenti con una virgola dentro: diventa subito chip
		if (text.includes(',')) commit();
	}
	function onChange() {
		// scelto dall'elenco dei suggerimenti
		if (offered.includes(text.trim().toLowerCase())) commit();
	}
</script>

<!-- il clic sul riquadro porta al campo; da tastiera ci si arriva già -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
	class="flex min-h-11 w-full flex-wrap items-center gap-1.5 rounded-md border border-input bg-transparent px-2 py-1.5 text-base shadow-xs transition-[color,box-shadow] focus-within:border-ring focus-within:ring-[3px] focus-within:ring-ring/50 md:min-h-9 md:text-sm dark:bg-input/30"
	onclick={() => input?.focus()}
>
	<ul class="contents" aria-label={m.tags_current()}>
		{#each value as tag, i (tag)}
			<li
				class="inline-flex items-center gap-0.5 rounded-md border border-primary/25 bg-primary/8 py-0.5 pr-0.5 pl-2 text-sm font-medium text-primary"
			>
				{tag}
				<button
					bind:this={chips[i]}
					type="button"
					class="inline-flex size-6 items-center justify-center rounded-sm outline-none hover:bg-primary/15 focus-visible:ring-[3px] focus-visible:ring-ring max-md:size-7"
					aria-label={m.tags_remove({ tag })}
					onclick={() => remove(i, true)}
					onkeydown={(e) => onChipKey(e, i)}
				>
					<XIcon class="size-3.5" aria-hidden="true" />
				</button>
			</li>
		{/each}
	</ul>
	<input
		bind:this={input}
		{id}
		bind:value={text}
		list={offered.length ? `${id}-suggestions` : undefined}
		autocomplete="off"
		enterkeyhint="done"
		aria-describedby={describedBy}
		placeholder={value.length ? '' : placeholder}
		class="h-8 min-w-24 flex-1 bg-transparent outline-none placeholder:text-muted-foreground"
		onkeydown={onInputKey}
		oninput={onInput}
		onchange={onChange}
		onblur={() => commit()}
	/>
	{#if offered.length}
		<datalist id={`${id}-suggestions`}>
			{#each offered as s (s)}<option value={s}></option>{/each}
		</datalist>
	{/if}
</div>
<p class="sr-only" aria-live="polite">{announcement}</p>
