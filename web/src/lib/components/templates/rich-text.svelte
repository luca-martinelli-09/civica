<script lang="ts">
	import BoldIcon from '@lucide/svelte/icons/bold';
	import Heading2Icon from '@lucide/svelte/icons/heading-2';
	import ItalicIcon from '@lucide/svelte/icons/italic';
	import ListIcon from '@lucide/svelte/icons/list';
	import { Button } from '#lib/components/ui/button/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { cleanRich } from '#lib/template-texts.js';

	/** Un testo del modello: formato essenziale e campi da inserire, niente codice. */
	let {
		id,
		label,
		html,
		fields,
		onchange
	}: {
		id: string;
		label: string;
		html: string;
		fields: string[];
		onchange: (html: string) => void;
	} = $props();

	let editor = $state<HTMLDivElement>();
	let field = $state('');
	// il contenuto iniziale si scrive una volta: poi lo tiene il browser
	$effect(() => {
		if (editor && !editor.dataset.ready) {
			// il testo viene dal modello salvato: solo i tag di formato, niente attributi né script
			// eslint-disable-next-line svelte/no-dom-manipulating -- Svelte non rende figli in questo div: li scrive l'utente
			editor.innerHTML = cleanRich(html);
			editor.dataset.ready = '1';
		}
	});
	function exec(command: string, value?: string) {
		editor?.focus();
		document.execCommand(command, false, value);
		onchange(editor?.innerHTML ?? '');
	}
	function insert() {
		if (!field) return;
		exec('insertText', `{{ ${field} }}`);
		field = '';
	}
</script>

<div class="flex flex-col gap-2">
	<span id={`${id}-label`} class="text-sm font-medium">{label}</span>
	<div class="flex flex-wrap items-center gap-1" role="toolbar" aria-labelledby={`${id}-label`}>
		<Button size="icon-sm" variant="ghost" aria-label={m.tpl_bold()} onclick={() => exec('bold')}>
			<BoldIcon />
		</Button>
		<Button
			size="icon-sm"
			variant="ghost"
			aria-label={m.tpl_italic()}
			onclick={() => exec('italic')}
		>
			<ItalicIcon />
		</Button>
		<Button
			size="icon-sm"
			variant="ghost"
			aria-label={m.tpl_heading()}
			onclick={() => exec('formatBlock', 'h2')}
		>
			<Heading2Icon />
		</Button>
		<Button
			size="icon-sm"
			variant="ghost"
			aria-label={m.tpl_list()}
			onclick={() => exec('insertUnorderedList')}
		>
			<ListIcon />
		</Button>
		<Choice
			class="w-fit"
			aria-label={m.tpl_insert_field()}
			items={[
				{ value: '', label: m.tpl_insert_field() },
				...fields.map((f) => ({ value: f, label: f }))
			]}
			value={field}
			onchange={(v) => {
				field = v;
				insert();
			}}
		/>
	</div>
	<div
		bind:this={editor}
		{id}
		role="textbox"
		tabindex="0"
		aria-multiline="true"
		aria-labelledby={`${id}-label`}
		contenteditable="true"
		oninput={() => onchange(editor?.innerHTML ?? '')}
		class="min-h-24 rounded-md border bg-background px-3 py-2 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 [&_h2]:text-base [&_h2]:font-semibold [&_li]:ml-4 [&_li]:list-disc [&_p]:mb-2"
	></div>
</div>
