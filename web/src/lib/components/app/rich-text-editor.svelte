<script lang="ts">
	import { onMount } from 'svelte';
	import { Editor } from '@tiptap/core';
	import { TableKit } from '@tiptap/extension-table';
	import StarterKit from '@tiptap/starter-kit';
	import BoldIcon from '@lucide/svelte/icons/bold';
	import Heading2Icon from '@lucide/svelte/icons/heading-2';
	import Heading3Icon from '@lucide/svelte/icons/heading-3';
	import ItalicIcon from '@lucide/svelte/icons/italic';
	import LinkIcon from '@lucide/svelte/icons/link';
	import ListIcon from '@lucide/svelte/icons/list';
	import ListOrderedIcon from '@lucide/svelte/icons/list-ordered';
	import Redo2Icon from '@lucide/svelte/icons/redo-2';
	import TableIcon from '@lucide/svelte/icons/table';
	import UnderlineIcon from '@lucide/svelte/icons/underline';
	import Undo2Icon from '@lucide/svelte/icons/undo-2';
	import type { Component } from 'svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Popover from '#lib/components/ui/popover/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Un testo lungo con titoli, grassetto, elenchi, link e tabelle, anche incollati da Word o da una
	 * pagina web. I formati sono quelli che il server tiene (`src/rich_text.rs`): uno nuovo va messo
	 * in tutti e due. `value` è HTML, vuoto se non c'è testo.
	 */
	let {
		id,
		label,
		value = $bindable('')
	}: { id: string; label: string; value?: string } = $props();

	let element = $state<HTMLDivElement>();
	// `$state.raw`: l'editor ha il suo stato, qui serve solo sapere quando cambia (`version`)
	let editor = $state.raw<Editor>();
	let version = $state(0);

	onMount(() => {
		const created = new Editor({
			element,
			content: value,
			extensions: [
				StarterKit.configure({
					heading: { levels: [2, 3] },
					blockquote: false,
					code: false,
					codeBlock: false,
					horizontalRule: false,
					strike: false,
					link: { openOnClick: false, defaultProtocol: 'https' }
				}),
				TableKit.configure({ table: { resizable: false } })
			],
			editorProps: {
				attributes: {
					id,
					role: 'textbox',
					'aria-multiline': 'true',
					'aria-labelledby': `${id}-label`,
					class: 'rich-text min-h-64 px-4 py-3 text-sm leading-relaxed outline-none'
				}
			},
			onTransaction: () => version++,
			onUpdate: ({ editor }) => (value = editor.isEmpty ? '' : editor.getHTML())
		});
		editor = created;
		return () => created.destroy();
	});

	/** Se il formato è attivo dove sta il cursore. */
	const active = (name: string, attributes?: Record<string, unknown>) =>
		version >= 0 && !!editor?.isActive(name, attributes);
	const run = () => editor!.chain().focus();

	const formats: { label: string; icon: Component; on: () => boolean; toggle: () => void }[] = [
		{
			label: m.rt_heading(),
			icon: Heading2Icon,
			on: () => active('heading', { level: 2 }),
			toggle: () => run().toggleHeading({ level: 2 }).run()
		},
		{
			label: m.rt_subheading(),
			icon: Heading3Icon,
			on: () => active('heading', { level: 3 }),
			toggle: () => run().toggleHeading({ level: 3 }).run()
		},
		{
			label: m.tpl_bold(),
			icon: BoldIcon,
			on: () => active('bold'),
			toggle: () => run().toggleBold().run()
		},
		{
			label: m.tpl_italic(),
			icon: ItalicIcon,
			on: () => active('italic'),
			toggle: () => run().toggleItalic().run()
		},
		{
			label: m.rt_underline(),
			icon: UnderlineIcon,
			on: () => active('underline'),
			toggle: () => run().toggleUnderline().run()
		},
		{
			label: m.tpl_list(),
			icon: ListIcon,
			on: () => active('bulletList'),
			toggle: () => run().toggleBulletList().run()
		},
		{
			label: m.rt_numbered_list(),
			icon: ListOrderedIcon,
			on: () => active('orderedList'),
			toggle: () => run().toggleOrderedList().run()
		}
	];

	const tableActions: { label: string; run: () => void }[] = [
		{ label: m.rt_row_add(), run: () => run().addRowAfter().run() },
		{ label: m.rt_column_add(), run: () => run().addColumnAfter().run() },
		{ label: m.rt_row_remove(), run: () => run().deleteRow().run() },
		{ label: m.rt_column_remove(), run: () => run().deleteColumn().run() },
		{ label: m.rt_table_remove(), run: () => run().deleteTable().run() }
	];

	let linkOpen = $state(false);
	let address = $state('');
	function openLink(open: boolean) {
		if (open) address = editor?.getAttributes('link').href ?? '';
	}
	function applyLink() {
		const text = address.trim();
		linkOpen = false;
		if (!text) return void run().extendMarkRange('link').unsetLink().run();
		const href = /^(https?:|mailto:|tel:)/i.test(text)
			? text
			: text.includes('@')
				? `mailto:${text}`
				: `https://${text}`;
		// senza niente di selezionato il link è l'indirizzo stesso
		if (editor!.state.selection.empty && !active('link'))
			run()
				.insertContent({ type: 'text', text, marks: [{ type: 'link', attrs: { href } }] })
				.run();
		else run().extendMarkRange('link').setLink({ href }).run();
	}
	/** Chiuso un menu si torna a scrivere, non sul pulsante. */
	function backToText(event: Event) {
		event.preventDefault();
		editor?.commands.focus();
	}
</script>

<div class="flex flex-col gap-2">
	<span id={`${id}-label`} class="text-sm font-medium">{label}</span>
	<div
		class="rounded-md border border-input bg-background focus-within:border-ring has-[[aria-invalid=true]]:border-destructive"
	>
		<div
			class="sticky top-0 z-10 flex flex-wrap items-center gap-1 rounded-t-md border-b bg-muted p-1"
			role="toolbar"
			aria-label={m.rt_toolbar({ label })}
			aria-controls={id}
		>
			{#each formats as f (f.label)}
				<Button
					size="icon-sm"
					variant={f.on() ? 'secondary' : 'ghost'}
					aria-label={f.label}
					title={f.label}
					aria-pressed={f.on()}
					onclick={f.toggle}
				>
					<f.icon />
				</Button>
			{/each}
			<Popover.Root bind:open={linkOpen} onOpenChange={openLink}>
				<Popover.Trigger>
					{#snippet child({ props })}
						<Button
							{...props}
							size="icon-sm"
							variant={active('link') ? 'secondary' : 'ghost'}
							aria-label={m.rt_link()}
							title={m.rt_link()}
						>
							<LinkIcon />
						</Button>
					{/snippet}
				</Popover.Trigger>
				<Popover.Content align="start" onCloseAutoFocus={backToText}>
					<Field.Field>
						<Field.FieldLabel for={`${id}-link`}>{m.rt_link_address()}</Field.FieldLabel>
						<Input
							id={`${id}-link`}
							placeholder="https://"
							bind:value={address}
							onkeydown={(e) => {
								if (e.key !== 'Enter') return;
								e.preventDefault();
								applyLink();
							}}
						/>
						<Field.FieldDescription>{m.rt_link_hint()}</Field.FieldDescription>
					</Field.Field>
					<Button size="sm" onclick={applyLink}>{m.rt_link_apply()}</Button>
				</Popover.Content>
			</Popover.Root>
			{#if active('table')}
				<DropdownMenu.Root>
					<DropdownMenu.Trigger>
						{#snippet child({ props })}
							<Button
								{...props}
								size="icon-sm"
								variant="secondary"
								aria-label={m.rt_table_edit()}
								title={m.rt_table_edit()}
							>
								<TableIcon />
							</Button>
						{/snippet}
					</DropdownMenu.Trigger>
					<DropdownMenu.Content align="start" class="w-auto" onCloseAutoFocus={backToText}>
						<DropdownMenu.Group>
							{#each tableActions as a (a.label)}
								<DropdownMenu.Item onSelect={a.run}>{a.label}</DropdownMenu.Item>
							{/each}
						</DropdownMenu.Group>
					</DropdownMenu.Content>
				</DropdownMenu.Root>
			{:else}
				<Button
					size="icon-sm"
					variant="ghost"
					aria-label={m.rt_table()}
					title={m.rt_table()}
					onclick={() => run().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()}
				>
					<TableIcon />
				</Button>
			{/if}
			<span class="ms-auto flex gap-1">
				<Button
					size="icon-sm"
					variant="ghost"
					aria-label={m.rt_undo()}
					title={m.rt_undo()}
					disabled={version < 0 || !editor?.can().undo()}
					onclick={() => run().undo().run()}
				>
					<Undo2Icon />
				</Button>
				<Button
					size="icon-sm"
					variant="ghost"
					aria-label={m.rt_redo()}
					title={m.rt_redo()}
					disabled={version < 0 || !editor?.can().redo()}
					onclick={() => run().redo().run()}
				>
					<Redo2Icon />
				</Button>
			</span>
		</div>
		<div bind:this={element}></div>
	</div>
</div>
