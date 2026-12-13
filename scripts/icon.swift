import AppKit

// Draw each size directly so the lettering stays sharp in Finder and the Dock.
for size in [16,32,128,256,512] {
    for scale in [1,2] {
        let pixels = size * scale
        let image = NSBitmapImageRep(bitmapDataPlanes:nil, pixelsWide:pixels, pixelsHigh:pixels,
            bitsPerSample:8, samplesPerPixel:4, hasAlpha:true, isPlanar:false,
            colorSpaceName:.deviceRGB, bytesPerRow:0, bitsPerPixel:0)!
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep:image)
        let factor = CGFloat(pixels)/1024
        NSGraphicsContext.current!.cgContext.scaleBy(x:factor,y:factor)
        let tile = NSBezierPath(roundedRect:NSRect(x:100,y:100,width:824,height:824),xRadius:184,yRadius:184)
        NSGradient(starting:NSColor(srgbRed:0.17,green:0.61,blue:1,alpha:1),
                   ending:NSColor(srgbRed:0.03,green:0.25,blue:0.79,alpha:1))!.draw(in:tile,angle:-90)
        let label = NSAttributedString(string:"txt",attributes:[
            .font:NSFont.systemFont(ofSize:430,weight:.bold),.foregroundColor:NSColor.white])
        let bounds = CTLineGetBoundsWithOptions(CTLineCreateWithAttributedString(label),.useGlyphPathBounds)
        let line = CTLineCreateWithAttributedString(label)
        let context = NSGraphicsContext.current!.cgContext
        context.textPosition = CGPoint(x:512-bounds.midX,y:518-bounds.midY)
        CTLineDraw(line,context)
        NSGraphicsContext.current = nil
        let suffix = scale == 2 ? "@2x" : ""
        try image.representation(using:.png,properties:[:])!.write(to:
            URL(fileURLWithPath:"dist/txt.iconset/icon_\(size)x\(size)\(suffix).png"))
    }
}
